//! The registry of property definitions: the built-in table plus the project's own,
//! found by id, full name (`device.rated_voltage`) or short name (`rated_voltage`
//! within an object kind). A facade over `properties`, which keeps the text API and
//! the values; `docs/roadmap/plans/2-6-schema-registry.md`.

use crate::model::properties::{ObjectClass, PropDef, PropId, Values};
use crate::model::Project;
use crate::properties::{self, check_user_key, split_key};
use openecraft_i18n::tr_fmt;
use std::collections::HashMap;
use std::sync::OnceLock;

struct Builtin {
    by_name: HashMap<&'static str, usize>,
    by_short: HashMap<&'static str, Vec<usize>>,
}

fn builtin_index() -> &'static Builtin {
    static INDEX: OnceLock<Builtin> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut by_short: HashMap<&'static str, Vec<usize>> = HashMap::new();
        for (i, d) in properties::builtin().iter().enumerate() {
            by_short.entry(short_name(&d.key)).or_default().push(i);
        }
        Builtin { by_name: properties::builtin().iter().enumerate().map(|(i, d)| (d.key.as_str(), i)).collect(), by_short }
    })
}

/// The built-in definition with this full name.
pub fn builtin_by_name(name: &str) -> Option<&'static PropDef> {
    builtin_index().by_name.get(name).map(|&i| &properties::builtin()[i])
}

/// `rated_voltage` of `device.rated_voltage`; a name without a dot is its own short name.
pub fn short_name(name: &str) -> &str {
    name.split_once('.').map_or(name, |(_, s)| s)
}

/// Read access to every definition of a project. Built-in lookups use indexes made
/// once; the project's own definitions are few and searched in place.
#[derive(Clone, Copy)]
pub struct Schema<'a> {
    prj: &'a Project,
}

impl<'a> Schema<'a> {
    pub fn of(prj: &'a Project) -> Schema<'a> {
        Schema { prj }
    }

    fn own(&self) -> &'a [PropDef] {
        &self.prj.property_db.properties
    }

    /// Built-in definitions first, then the project's own.
    pub fn iter(&self) -> impl Iterator<Item = &'a PropDef> {
        properties::builtin().iter().chain(self.own().iter())
    }

    /// The definitions that apply to an object kind.
    pub fn all(&self, kind: ObjectClass) -> impl Iterator<Item = &'a PropDef> {
        self.iter().filter(move |d| applies(d, kind))
    }

    pub fn by_id(&self, id: PropId) -> Option<&'a PropDef> {
        if id.is_none() {
            return None;
        }
        if id.is_builtin() {
            return properties::builtin().get(id.0 as usize - 1);
        }
        self.own().iter().find(|d| d.id == id)
    }

    /// By full name, without index.
    pub fn by_name(&self, name: &str) -> Option<&'a PropDef> {
        builtin_by_name(name).or_else(|| self.own().iter().find(|d| d.key == name))
    }

    /// By the short name within a kind. `Ok(None)` = none; two definitions with the
    /// same short name are an error naming both.
    pub fn by_short_name(&self, kind: ObjectClass, short: &str) -> Result<Option<&'a PropDef>, String> {
        let builtin = builtin_index().by_short.get(short).into_iter().flatten().map(|&i| &properties::builtin()[i]);
        let own = self.own().iter().filter(|d| short_name(&d.key) == short);
        let mut found = builtin.chain(own).filter(|d| applies(d, kind));
        let first = found.next();
        match (first, found.next()) {
            (Some(a), Some(b)) => Err(tr_fmt!("{} is ambiguous: {} and {}", short, a.key, b.key)),
            (d, _) => Ok(d),
        }
    }
}

/// Whether a definition applies to objects of a kind.
pub fn applies(d: &PropDef, kind: ObjectClass) -> bool {
    if d.kinds.is_empty() { d.class == kind } else { d.kinds.contains(&kind) }
}

/// Gives a user defined property a new key. Its id stays and so do its values and
/// the property texts placed on pages; the formats of block properties and report
/// and view definitions that read it name it anew. Returns the number of values moved.
pub fn rename(prj: &mut Project, id: PropId, new_key: &str) -> Result<usize, String> {
    let Some(old) = Schema::of(prj).by_id(id).filter(|d| !d.builtin).map(|d| d.key.clone()) else {
        return Err(tr_fmt!("No user defined property {}", id.0));
    };
    if old == new_key {
        return Ok(0);
    }
    check_user_key(new_key)?;
    if Schema::of(prj).by_name(new_key).is_some() {
        return Err(tr_fmt!("{} is already defined", new_key));
    }
    let maps: Vec<&Values> = std::iter::once(&prj.info.properties)
        // A user defined key is never a field of a page or a symbol.
        .chain(prj.whole_pages().map(|pg| pg.values.rest()))
        .chain(prj.pages.iter().flat_map(|pg| pg.symbols.iter()).chain(prj.switched_off().flat_map(|item| item.symbols())).map(|s| s.values.rest()))
        .chain(prj.devices.values().map(|d| &d.values))
        .chain(prj.cables.iter().map(|c| &c.values))
        .chain(prj.property_db.functions.iter().map(|f| &f.defaults))
        .chain(std::iter::once(&prj.property_db.project_defaults))
        .chain(prj.whole_pages().flat_map(|pg| pg.regions.iter()).map(|r| &r.values))
        .collect();
    if maps.iter().any(|v| v.keys().any(|k| split_key(k).0 == new_key)) {
        return Err(tr_fmt!("{} already has values", new_key));
    }
    // The formats that read the property show its new name; their bindings keep their
    // meaning. Names no binding covers yet are bound first (a property defined after the
    // format that reads it), and a text that cannot say the new name stops the rename.
    for (i, f) in crate::block_format::rebound(prj) {
        prj.property_db.properties[i].format = f;
    }
    let reports = report_formats(prj, id);
    if let Some(d) = prj.property_db.properties.iter_mut().find(|d| d.id == id) {
        d.key = new_key.into();
    }
    let renamed: Result<Vec<(usize, crate::model::properties::FormatDef)>, String> = prj
        .property_db
        .properties
        .iter()
        .enumerate()
        .filter(|(_, d)| d.format.bindings.iter().any(|b| b.id == id))
        .map(|(i, d)| crate::block_format::renamed(prj, d, id, &old, new_key).map(|f| (i, f)))
        .collect();
    let renamed = renamed.and_then(|formats| Ok((formats, report_texts(prj, &reports, id, &old, new_key)?)));
    let (renamed, texts) = match renamed {
        Ok(r) => r,
        Err(e) => {
            if let Some(d) = prj.property_db.properties.iter_mut().find(|d| d.id == id) {
                d.key = old;
            }
            return Err(e);
        }
    };
    let moved = |k: &str| -> Option<String> { (split_key(k).0 == old).then(|| format!("{new_key}{}", &k[old.len()..])) };
    let mut n = 0;
    let mut values = |v: &mut Values| {
        for k in v.keys().filter(|k| moved(k).is_some()).cloned().collect::<Vec<_>>() {
            if let (Some(val), Some(to)) = (v.remove(&k), moved(&k)) {
                v.insert(to, val);
                n += 1;
            }
        }
    };
    values(&mut prj.info.properties);
    prj.whole_pages_mut().for_each(|pg| pg.values.edit(&mut values));
    prj.each_symbol_mut(&mut |s| s.values.edit(&mut values));
    prj.devices.values_mut().for_each(|d| values(&mut d.values));
    prj.cables.iter_mut().for_each(|c| values(&mut c.values));
    prj.property_db.functions.iter_mut().for_each(|f| values(&mut f.defaults));
    values(&mut prj.property_db.project_defaults);
    prj.whole_pages_mut().flat_map(|pg| pg.regions.iter_mut()).for_each(|r| values(&mut r.values));
    let rekey = |pp: &mut crate::model::PlacedProp| {
        if let Some(k) = moved(&pp.key) {
            pp.key = k;
        }
    };
    prj.each_symbol_mut(&mut |s| s.props.iter_mut().for_each(rekey));
    prj.property_db.schemes.iter_mut().flat_map(|s| s.entries.iter_mut()).for_each(rekey);
    for (i, f) in renamed {
        prj.property_db.properties[i].format = f;
    }
    for (r, i, text) in texts {
        let format = match r {
            Defined::Report(0, r) => prj.forms.report_defs[r].formats_mut().nth(i),
            Defined::Report(shelf, r) => prj.standards.libraries.values_mut().nth(shelf - 1).and_then(|l| l.report_definition[r].formats_mut().nth(i)),
            Defined::View(v) => prj.forms.view_defs[v].formats_mut().nth(i),
        };
        if let Some(f) = format {
            *f = text;
        }
    }
    Ok(n)
}

/// A report definition of the project or of one of its standards, or a view definition of the project, by its index.
#[derive(Clone, Copy)]
enum Defined {
    /// Of which of [`Project::shelves`] (0: General), and which of its definitions.
    Report(usize, usize),
    View(usize),
}

impl Defined {
    fn root(self, prj: &Project) -> &crate::model::forms::ReportRoot {
        match self {
            Defined::Report(shelf, r) => &prj.shelves().nth(shelf).expect("a shelf of the project").report_definition[r].root,
            Defined::View(v) => &prj.forms.view_defs[v].root,
        }
    }
}

/// The formats of the report definitions, those of the standards too, and the view definitions that read the property `id`: the definition, the index
/// of the format in it, the place its text begins in the format bound ([`ReportDef::at_object`]), and a property
/// of the name of the definition that has this format.
///
/// [`ReportDef::at_object`]: crate::model::forms::ReportDef::at_object
fn report_formats(prj: &Project, id: PropId) -> Vec<(Defined, usize, usize, PropDef)> {
    let defs = prj.shelves().enumerate().flat_map(|(shelf, s)| s.report_definition.iter().enumerate().map(move |(r, def)| (Defined::Report(shelf, r), def)));
    let reports = defs.map(|(at, def)| (at, &def.name, def.formats().enumerate().map(|(i, text)| def.at_object(i, text)).collect::<Vec<_>>()));
    let views = prj.forms.view_defs.iter().enumerate().map(|(v, def)| (Defined::View(v), &def.name, def.formats().map(|text| (text.clone(), 0)).collect()));
    let mut out = Vec::new();
    for (r, name, formats) in reports.chain(views) {
        let classes = crate::block_format::root_classes(r.root(prj));
        for (i, (text, start)) in formats.into_iter().enumerate() {
            let d = PropDef { key: name.clone(), ..Default::default() };
            // A text that does not parse reads nothing.
            let Ok(format) = crate::block_format::bind_in(prj, &classes, &text, &[]) else { continue };
            if format.bindings.iter().any(|b| b.id == id && b.start >= start) {
                out.push((r, i, start, PropDef { format, ..d }));
            }
        }
    }
    out
}

/// The texts of [`report_formats`] after the rename, with their places.
fn report_texts(prj: &Project, formats: &[(Defined, usize, usize, PropDef)], id: PropId, old: &str, new_key: &str) -> Result<Vec<(Defined, usize, String)>, String> {
    let own_text = |start: usize, before: &PropDef, after: crate::model::properties::FormatDef| -> String {
        if start == 0 {
            return after.text;
        }
        // The set before the text may have grown or shrunk with the name.
        let spans = before.format.bindings.iter().zip(&after.bindings).filter(|(b, _)| b.start < start);
        let start = spans.fold(start, |at, (b, a)| at + (a.end - a.start) - (b.end - b.start));
        after.text[start..after.text.len() - crate::model::forms::ReportDef::AFTER.len()].to_string()
    };
    let renamed = |r: Defined, d: &PropDef| {
        let classes = crate::block_format::root_classes(r.root(prj));
        crate::block_format::renamed_in(prj, &classes, d, id, old, new_key)
    };
    formats.iter().map(|(r, i, start, d)| renamed(*r, d).map(|f| (*r, *i, own_text(*start, d, f)))).collect()
}

/// Removes a user defined property with its values by id (see `properties::undefine`).
pub fn remove(prj: &mut Project, id: PropId) -> Result<usize, String> {
    let key = Schema::of(prj).by_id(id).filter(|d| !d.builtin).map(|d| d.key.clone());
    match key {
        Some(k) => properties::undefine(prj, &k),
        None => Err(tr_fmt!("No user defined property {}", id.0)),
    }
}

pub mod path;

#[cfg(test)]
mod tests;
