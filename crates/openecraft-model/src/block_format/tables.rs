//! Replacement tables of the formats (`replace(value, "colours")`, roadmap 2.7 PR 6): at
//! three levels, the most specific first. A table written in the format is the local level
//! (a list of pairs, see `format_lang`); the tables of the project (`Library::project_replacements`)
//! come next and the global ones (`Library::replacements`, which travel with the property
//! library file) last, each as the first standard of the project that has it writes it
//! (`Project::library_table`, roadmap 3.6). A project table may fall back to the global one of the same name for the
//! values it does not list; a value no table lists stays as it is.
//!
//! A table a format names with a text literal is in use: it cannot be removed while it is
//! the last one of its name. (A name that a format computes is not found, so such a table
//! is not protected.)

use crate::format_lang;
use crate::model::properties::{Library, ReplacementTable};
use crate::model::Project;
use openecraft_i18n::tr_fmt;
use std::collections::BTreeSet;

/// Where a table is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// The tables of this project alone.
    Project,
    /// The tables of the property library, shared with every project that uses it.
    Global,
}

impl Level {
    pub const ALL: [Level; 2] = [Level::Project, Level::Global];

    /// The name in the API.
    pub fn key(self) -> &'static str {
        match self {
            Level::Project => "project",
            Level::Global => "global",
        }
    }

    pub fn from_key(key: &str) -> Option<Level> {
        Level::ALL.into_iter().find(|l| l.key() == key.trim())
    }
}

/// No table of the name asked for exists at any level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoTable;

/// The tables of one level.
pub fn at(db: &Library, level: Level) -> &[ReplacementTable] {
    match level {
        Level::Project => &db.project_replacements,
        Level::Global => &db.replacements,
    }
}

fn at_mut(db: &mut Library, level: Level) -> &mut Vec<ReplacementTable> {
    match level {
        Level::Project => &mut db.project_replacements,
        Level::Global => &mut db.replacements,
    }
}

/// The table of this name at a level.
pub fn find<'a>(db: &'a Library, level: Level, name: &str) -> Option<&'a ReplacementTable> {
    at(db, level).iter().find(|t| t.name == name)
}

fn entry(table: &ReplacementTable, key: &str) -> Option<String> {
    table.entries.iter().find(|e| e.value == key).map(|e| e.text.clone())
}

/// Whether a format finds a table of this name: the project's, or a global one of its standards.
pub fn exists(prj: &Project, name: &str) -> bool {
    find(&prj.property_db, Level::Project, name).is_some() || prj.library_table(name).is_some()
}

/// What the tables of the model give a key: the project's table of this name first, then
/// the global one of its standards when the project has none or its table falls back. `Err(NoTable)`: no table of
/// that name at any level; `Ok(None)`: the table does not list the key.
pub fn lookup(prj: &Project, name: &str, key: &str) -> Result<Option<String>, NoTable> {
    let global = || prj.library_table(name);
    match find(&prj.property_db, Level::Project, name) {
        Some(t) => match entry(t, key) {
            Some(to) => Ok(Some(to)),
            None if t.fallback => Ok(global().and_then(|g| entry(g, key))),
            None => Ok(None),
        },
        None => global().map(|g| entry(g, key)).ok_or(NoTable),
    }
}

/// Defines a table at a level or replaces the one of its name.
pub fn define(db: &mut Library, level: Level, table: ReplacementTable) -> Result<(), String> {
    if table.name.trim().is_empty() || table.name != table.name.trim() {
        return Err(tr_fmt!("The name of a replacement table must not be empty or start or end with a blank"));
    }
    if level == Level::Global && table.fallback {
        return Err(tr_fmt!("A global replacement table has no next level to fall back to"));
    }
    for (i, e) in table.entries.iter().enumerate() {
        if table.entries[..i].iter().any(|x| x.value == e.value) {
            return Err(tr_fmt!("The value {} is in the replacement table {} twice", e.value, table.name));
        }
    }
    let tables = at_mut(db, level);
    match tables.iter_mut().find(|t| t.name == table.name) {
        Some(t) => *t = table,
        None => tables.push(table),
    }
    Ok(())
}

/// The tables the formats name with a text literal, with the keys of the properties and the names of the report
/// definitions (as the standards of the project have them) and view definitions that name them: a table, then who
/// names it, in the order of the definitions.
pub fn used(prj: &Project) -> Vec<(String, String)> {
    let properties = prj.property_db.properties.iter().map(|d| (&d.key, &d.format.text));
    let reports = prj.resolved_items("report_definition", |s| s.report_definition).into_iter().flat_map(|d| d.formats().map(move |f| (&d.name, f)));
    let views = prj.forms.view_defs.iter().flat_map(|v| v.formats().map(move |f| (&v.name, f)));
    let mut out = Vec::new();
    // Few formats name a table: the others are not parsed.
    for (owner, text) in properties.chain(reports).chain(views).filter(|(_, text)| text.contains("replace")) {
        let Ok(tree) = super::parse(text) else { continue };
        for table in format_lang::replacement_tables(&tree) {
            let found = (table, owner.clone());
            if !out.contains(&found) {
                out.push(found);
            }
        }
    }
    out
}

/// The names of the global tables the formats read ([`used`]): not one the project's own table hides whole.
pub fn used_global(prj: &Project) -> BTreeSet<String> {
    let hidden = |name: &str| find(&prj.property_db, Level::Project, name).is_some_and(|t| !t.fallback);
    used(prj).into_iter().map(|(table, _)| table).filter(|t| !hidden(t)).collect()
}

/// Removes the table of this name at a level; returns the number of entries it had. A table
/// a format names is kept as long as no table of that name stays at the other level or in a standard; a global one
/// a standard shadows is not removed.
pub fn remove(prj: &mut Project, level: Level, name: &str) -> Result<usize, String> {
    if level == Level::Global {
        prj.refuse_shadowed("table", name)?;
    }
    let Some(at) = at(&prj.property_db, level).iter().position(|t| t.name == name) else {
        return Err(tr_fmt!("No {} replacement table {}", level.key(), name));
    };
    let stays = match level {
        Level::Project => prj.library_table(name).is_some(),
        Level::Global => find(&prj.property_db, Level::Project, name).is_some() || prj.in_other_standard("table", name),
    };
    if !stays {
        let mut readers: Vec<String> = used(prj).into_iter().filter(|(t, _)| t == name).map(|(_, key)| key).collect();
        readers.dedup();
        if !readers.is_empty() {
            return Err(tr_fmt!("The replacement table {} is used by the format of {}", name, readers.join(", ")));
        }
    }
    let n = at_mut(&mut prj.property_db, level).remove(at).entries.len();
    if level == Level::Global {
        prj.drop_general_pin("table", name);
    }
    Ok(n)
}

#[cfg(test)]
mod tests;
