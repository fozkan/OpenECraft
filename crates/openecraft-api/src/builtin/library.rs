//! Library items: the items of the project's library (parts, symbols, forms, macros and the
//! other kinds of `openecraft_core::storage::library`) with their IDs and content hashes.

use crate::params::{optional, param, Args, Kind, Param};
use crate::{Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::model::Project;
use openecraft_core::fsys::FileSystem;
use openecraft_core::storage::library;
use openecraft_core::{forms::{self, FormLibrary}, properties};
use openecraft_core::store::{self, history::LibraryHistory, library_sync, library_watch};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub struct Library;

impl Plugin for Library {
    fn info(&self) -> Info {
        info("library", tr_const!("Library items"), tr_const!("The library items of the project with their IDs and content hashes"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_library_items",
        help: tr_const!("Lists the library items of the project with kind, key, ID and content hash; the hash changes with every change of the item, a rename included where the item holds its name"),
        params: &[optional("kind", Kind::Str, tr_const!("Only the items of this kind, e.g. part, symbol or title_block"))],
        run: |c, a| list(c.project(), a),
    },
    CtxSpec {
        name: "pin_library_revision",
        help: tr_const!("Pins a library item at the project's revision: a library sync lists it as pinned and neither replaces nor removes it, also when the source is newer, until it is unpinned"),
        params: &[
            param("kind", Kind::Str, tr_const!("The kind of the item, e.g. part, symbol or title_block")),
            param("key", Kind::Str, tr_const!("The key of the item; to unpin also the ID of the pin, as list_library_items gives it")),
            optional("unpin", Kind::Bool, tr_const!("Takes the pin back: a sync offers newer copies of the item again")),
            optional("standard", Kind::Str, tr_const!("The standard of the project that holds the item; default: general")),
        ],
        run: |c, a| c.edit(|p| pin_revision(p, a)),
    },
];

/// [`CTX_COMMANDS`]' `pin_library_revision`: the pin by the item's ID, so that it follows a rename.
fn pin_revision(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let (kind, key) = (a.req("kind").trim(), a.req("key").trim());
    let standard = super::standards::standard_with_master(prj, a)?;
    let id = library::items(prj)?.items.into_iter().find(|i| i.standard == standard && i.kind == kind && i.key == key).map(|i| i.id);
    let pins = &mut prj.standards.revision_pins;
    if a.flag("unpin") {
        // The item's ID, the one derived from the key, or the key given as the ID of the pin: a
        // pin whose item is gone (renamed before, or with an ID of its own) is found by no key.
        let held = |id: &String| pins.get(kind).is_some_and(|ids| ids.contains(id));
        let Some(id) = [id, Some(Project::derived_standard_library_id(&standard, kind, key)), Some(key.to_string())].into_iter().flatten().find(held) else {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No {} {} is pinned", kind, key)));
        };
        if let Some(ids) = pins.get_mut(kind) {
            ids.remove(&id);
        }
        pins.retain(|_, ids| !ids.is_empty());
    } else {
        let id = id.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("The project has no library item {} of the kind {}", key, kind)))?;
        pins.entry(kind.to_string()).or_default().insert(id);
    }
    Ok(json!({ "revision_pins": prj.standards.revision_pins }))
}

fn list(prj: &Project, a: &Args) -> Result<Value, String> {
    let kind = a.str("kind").filter(|k| !k.is_empty());
    let kinds = library::kinds();
    if let Some(kind) = kind.filter(|k| !kinds.contains(k)) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown kind of library item: {} (kinds: {})", kind, kinds.join(", "))));
    }
    let listed = library::items(prj)?;
    let items: Vec<Value> = listed.items.into_iter().filter(|i| kind.is_none_or(|k| i.kind == k)).map(|i| json!(i)).collect();
    let skipped: Vec<Value> = listed.skipped.into_iter().filter(|s| kind.is_none_or(|k| s.kind == k)).map(|s| json!(s)).collect();
    Ok(json!({ "items": items, "skipped": skipped, "revision_pins": prj.standards.revision_pins }))
}

/// A tool on the project folder, offered by the hosts that have one: the command line's tool
/// and the editor's host take its name, help text and parameters from here and answer alike.
pub struct FolderTool {
    pub name: &'static str,
    pub help: &'static str,
    pub params: &'static [Param],
}

/// The revisions of the library items of the project folder (3.13 PR 3).
pub const HISTORY: FolderTool = FolderTool {
    name: "library_history",
    help: tr_const!("Shows the history of the library items of a project folder: every item with its hash, changed date and number of revisions, or with kind and key the revisions of one item (date, author, front end, command, hash and previous hash); items changed outside the history and lines that could not be read are named in notes"),
    params: &[
        optional("kind", Kind::Str, tr_const!("Only the items of this kind, e.g. part, symbol or title_block")),
        optional("key", Kind::Str, tr_const!("The key of one item (with kind): its revisions")),
        optional("standard", Kind::Str, tr_const!("Only the items of this standard, e.g. general; default: of every standard, with key General's first")),
    ],
};

/// The sync of the project's library from another folder (3.13 PR 4).
pub const SYNC: FolderTool = FolderTool {
    name: "sync_library",
    help: tr_const!("Synchronizes the library items of the project from another project folder or library folder: an item newer in the source or new is taken, one the project changed later, removed or that changed on both sides is kept and listed with its case and both dates (older_in_source, removed_in_project, removed_in_source, both_changed, no_history); take names further items to take (or remove) despite their case"),
    params: &[
        optional("source", Kind::Str, tr_const!("The project folder (or its manifest) or library folder to synchronize from; default: the master library of the project (set_library_master)")),
        optional("standard", Kind::Str, tr_const!("The standard of the project whose items are synchronized, from its own master library; default: general")),
        optional("dry_run", Kind::Bool, tr_const!("Only list what the sync would take and keep; nothing is changed")),
        optional("take", Kind::Str, tr_const!("Further items to take despite their case, as <kind>:<key> separated by commas (the names the answer lists)")),
        optional("update_placements", Kind::Bool, tr_const!("Also update the placements of the 3D macros the sync changes (the answer lists them as panel_macros)")),
    ],
};

/// The library files of the project folder read back on request (3.5 PR 3).
pub const FILES: FolderTool = FolderTool {
    name: "apply_library_files",
    help: tr_const!("Reads the library files of the project folder that another program changed, added or removed (a text editor, a copy, a pull) back into the project as one undo step library_files; every file is read and compared by its hash. The answer lists the items applied as <kind>:<key> and a message for every file not applied (no library item of its folder, or one the project cannot read), which stays in the folder as it is"),
    params: &[],
};

/// The answer of [`FILES`]: the items applied, those that take the place of another standard's and the files refused.
pub fn files_answer(looked: &library_watch::LibraryFiles) -> Value {
    json!({ "applied": looked.applied, "notes": looked.notes, "invalid": looked.invalid })
}

/// The answer of [`HISTORY`] for the project `prj` and the history of its folder (none: not in one).
pub fn history(prj: &Project, folder: Option<&LibraryHistory>, a: &Args) -> Result<Value, String> {
    store::history::answer(folder, prj, a.str("kind"), a.str("key"), a.str("standard"))
}

/// [`SYNC`] of the project `prj` in the folder `folder` (none: not in one) on the file system
/// `fs`: the answer and the take, which the host makes one undo step after it left the notes
/// on its writer (`Writer::note_sync`).
pub fn sync(fs: &dyn FileSystem, prj: &Project, folder: Option<&Path>, a: &Args) -> Result<library_sync::Outcome, String> {
    let take: Vec<String> = a.str("take").unwrap_or_default().split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    let standard = super::standards::standard_with_master(prj, a)?;
    let master = prj.standards.master(&standard);
    let source = a.str("source").map(str::trim).filter(|s| !s.is_empty()).or(master).ok_or_else(|| tr("Name the folder to synchronize from: the project has no master library (set_library_master)").to_string())?;
    let mut outcome = library_sync::sync_standard(fs, prj, folder, Path::new(source), &standard, a.flag("dry_run"), &take, &super::standards::moved)?;
    if standard != library::STANDARD {
        outcome.answer["standard"] = json!(standard);
    }
    if let Some((next, _)) = &mut outcome.taken {
        if standard != library::STANDARD {
            outcome.answer["changed"] = super::standards::sync_changes(prj, next)?;
        }
        outcome.answer["panel_macros"] = panel_macro_placements(prj, next, a.flag("update_placements"));
    }
    Ok(outcome)
}

/// The 3D macros changed from `before` to `next` that have placements, with their number;
/// with `update`, their placements in `next` are updated and their enclosures listed
/// (3.9 PR 2). The take of a sync offers this; it is one undo step with the take.
pub fn panel_macro_placements(before: &Project, next: &mut Project, update: bool) -> Value {
    let changed = openecraft_core::panel::changed_with_placements(before, next);
    let list: Vec<Value> = changed
        .iter()
        .map(|m| {
            let placements = openecraft_core::panel::placements(next, &m.name);
            let done = if update { openecraft_core::panel::update_placements(next, m) } else { Default::default() };
            json!({ "macro": m.name, "placements": placements, "updated": done.groups, "enclosures": done.enclosures })
        })
        .collect();
    json!(list)
}

/// The by-name imports of the front ends (3.13 PR 6) keep the project's newer revisions: the
/// items of `lib` merged into a copy of `prj` with `merge`, those that [`library_sync::older`]
/// finds in the folder `folder` (none: the project is in none and has no history) are dropped by
/// `drop`, which asks for every entry of the library by its kind and key; gives the names
/// (`<kind>:<key>`) of the dropped ones, sorted. The command line and the editor call the same
/// functions, so their counts agree.
fn without_older<L: Clone>(fs: &dyn FileSystem, folder: Option<&Path>, prj: &Project, lib: &mut L, merge: impl Fn(&mut Project, L), drop: impl Fn(&mut L, &mut dyn FnMut(&str, &str) -> bool)) -> Result<Vec<String>, String> {
    let Some(dir) = folder else { return Ok(Vec::new()) };
    let mut incoming = prj.clone();
    merge(&mut incoming, lib.clone());
    let older = library_sync::older(fs, dir, prj, &incoming)?;
    // Only what the library holds is named: the merge can turn another item back too (a format that shows a renamed property).
    let mut dropped = BTreeSet::new();
    if !older.is_empty() {
        drop(lib, &mut |kind, key| {
            let found = older.contains(&(kind.to_string(), key.to_string()));
            if found {
                dropped.insert(format!("{kind}:{key}"));
            }
            found
        });
    }
    Ok(dropped.into_iter().collect())
}

/// A form library (title blocks, report schemes, report definitions, plot frames) without the items of
/// which the project holds a newer revision, and their names: the company forms of the parts server and
/// the editor's form library files.
pub fn forms_without_older(fs: &dyn FileSystem, folder: Option<&Path>, prj: &Project, lib: &mut FormLibrary) -> Result<Vec<String>, String> {
    without_older(
        fs,
        folder,
        prj,
        lib,
        |prj, lib| {
            forms::merge(prj, lib);
        },
        |lib, older| {
            lib.title_blocks.retain(|f| !older("title_block", &f.name));
            lib.schemes.retain(|s| !older("report_scheme", &s.name));
            lib.report_defs.retain(|d| !older("report_definition", &d.name));
            lib.frames.retain(|f| !older("plot_frame", &f.name));
        },
    )
}

/// A property library without the items of which the project holds a newer revision
/// (definitions, function definitions, schemes, replacement tables), and their names.
pub fn properties_without_older(fs: &dyn FileSystem, folder: Option<&Path>, prj: &Project, lib: &mut properties::Library) -> Result<Vec<String>, String> {
    without_older(
        fs,
        folder,
        prj,
        lib,
        |prj, lib| {
            let held: BTreeMap<_, _> = prj.property_db.properties.iter().filter(|d| !d.id.is_none()).map(|d| (d.id, (d.key.clone(), prj.library_id("property", &d.key)))).collect();
            properties::merge_library(prj, lib);
            // The merge finds a property by its id also under another key (renamed on one side): its library ID goes along.
            for d in &prj.property_db.properties {
                if let Some((_, id)) = held.get(&d.id).filter(|(key, _)| *key != d.key) {
                    prj.library_ids.entry("property".into()).or_default().insert(d.key.clone(), id.clone());
                }
            }
        },
        |lib, older| {
            lib.properties.retain(|d| !older("property", &d.key));
            lib.functions.retain(|f| !older("function_definition", &f.key));
            lib.schemes.retain(|s| !older("property_scheme", &s.name));
            lib.replacements.retain(|t| !older("table", &t.name));
        },
    )
}

#[cfg(test)]
mod tests;
