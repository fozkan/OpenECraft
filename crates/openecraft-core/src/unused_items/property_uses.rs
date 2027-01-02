//! Where the user defined properties of a project are used (F11.1): the count, the list for *Find where used* and the
//! definitions nothing uses.
//!
//! As in the module above, any text of the project that names the key or the ID of a property counts, so a field added
//! later is not missed; here each place is kept apart. A format may name a property by its short name too: the formats the
//! project evaluates ([`formats`]) are read as such.

use super::{items, places, unescaped, without_items, Texts};
use crate::block_format::{classes_of, root_classes, user_properties_in};
use crate::model::page_graphics::drawings_read;
use crate::model::{Project, SymbolInst};
use crate::properties::{self, Object, ObjectClass, PropDef, PropId};
use openecraft_i18n::tr;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What uses a property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum User {
    /// An object that has a value of it, shows it or names it in a text on it.
    Object(Object),
    /// A library item of the kind.
    Item(&'static str),
    /// What the project holds of a standard.
    Standard,
    /// A value set for the whole project.
    ProjectValues,
    /// Another field of the project.
    Settings,
    /// A page or the project kept with a revision.
    Revision,
    /// A value of an object that is switched off.
    SwitchedOff,
}

/// One place a property is used in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub user: User,
    /// The name of the object, item, standard, field or revision; empty where there is only one.
    pub name: String,
}

impl Use {
    fn object(object: Object, name: impl Into<String>) -> Use {
        Use { user: User::Object(object), name: name.into() }
    }

    fn item(kind: &'static str, name: &str) -> Use {
        Use { user: User::Item(kind), name: name.into() }
    }

    /// What uses it, for programs: the kind of the object or the library item.
    pub fn kind(&self) -> &'static str {
        match &self.user {
            User::Object(Object::Project) => "project",
            User::Object(Object::Page(_)) => "page",
            User::Object(Object::Device(_)) => "device",
            User::Object(Object::Cable(_)) => "cable",
            User::Object(Object::Part(_)) => "part",
            User::Object(_) => "function",
            User::Item(kind) => kind,
            User::Standard => "standard",
            User::ProjectValues => "project_values",
            User::Settings => "settings",
            User::Revision => "revision",
            User::SwitchedOff => "switched_off",
        }
    }

    /// What uses it and its name, for a list.
    pub fn title(&self) -> String {
        let kind = match &self.user {
            User::Object(Object::Project) => tr("Project"),
            User::Object(Object::Page(_)) => tr("Page"),
            User::Object(Object::Device(_)) => tr("Device"),
            User::Object(Object::Cable(_)) => tr("Cable"),
            User::Object(Object::Part(_)) => tr("Part"),
            User::Object(_) => tr("Function"),
            User::Item("property_scheme") => tr("Placement schemes"),
            User::Item(kind) => super::title(kind),
            User::Standard => tr("Standard"),
            User::ProjectValues => tr("Values set for the whole project"),
            User::Settings => tr("Settings"),
            User::Revision => tr("Revision"),
            User::SwitchedOff => tr("Switched off"),
        };
        if self.name.is_empty() { kind.to_string() } else { format!("{kind}: {}", self.name) }
    }
}

/// The places of every user defined property by its key, none for one nothing uses.
pub type Uses = BTreeMap<String, Vec<Use>>;

/// The places every user defined property of the project is used in: the objects in the order of the project, then the
/// library items, the settings and the revisions. Reads the whole project: for commands and jobs, not for a frame. Fails
/// when a drawing cannot be read: what it names is not known.
pub fn property_uses(prj: &Project) -> Result<Uses, String> {
    if prj.property_db.properties.is_empty() {
        return Ok(Uses::new());
    }
    drawings_read(|| {
        let mut f = Finder::new(prj);
        f.objects()?;
        f.items()?;
        f.settings()?;
        f.revisions()?;
        let mut uses = Uses::new();
        for (d, places) in prj.property_db.properties.iter().zip(f.found) {
            uses.entry(d.key.clone()).or_default().extend(places);
        }
        Ok(uses)
    })
    .and_then(|r: Result<Uses, String>| r)
}

/// Removes the user defined properties nothing uses and gives their keys. One that only another of them reads has a use
/// and stays.
pub fn remove_unused_properties(prj: &mut Project) -> Result<Vec<String>, String> {
    let gone = unused(&property_uses(prj)?);
    prj.property_db.properties.retain(|d| !gone.contains(&d.key));
    Ok(gone)
}

/// The keys of the properties without a use.
pub fn unused(uses: &Uses) -> Vec<String> {
    uses.iter().filter(|(_, places)| places.is_empty()).map(|(key, _)| key.clone()).collect()
}

/// The user defined properties the formats of the project name, each with the place of the format. These are all the texts
/// the format language evaluates; a new one is added here, or its short names are missed.
pub(super) fn formats(prj: &Project) -> Vec<(Use, PropId)> {
    let mut read: Vec<(Use, Vec<ObjectClass>, String)> = Vec::new();
    for (n, shelf) in prj.shelves().enumerate() {
        // The first shelf is the project's own.
        let standard = n.checked_sub(1).and_then(|n| prj.standards.libraries.keys().nth(n));
        let place = |kind: &'static str, name: &str| match standard {
            Some(s) => Use { user: User::Standard, name: s.clone() },
            None => Use::item(kind, name),
        };
        for def in shelf.report_definition.iter() {
            read.extend(def.formats().enumerate().map(|(i, text)| (place("report_definition", &def.name), root_classes(&def.root), def.at_object(i, text).0)));
        }
        for s in shelf.comparison_scheme.iter() {
            for rule in &s.kinds {
                let classes = classes_of(&PropDef { class: rule.kind.class(), ..Default::default() });
                read.extend(rule.keys.iter().map(|k| (place("comparison_scheme", &s.name), classes.clone(), k.format.clone())));
            }
        }
    }
    for def in &prj.forms.view_defs {
        read.extend(def.formats().map(|text| (Use::item("view_definition", &def.name), root_classes(&def.root), text.clone())));
    }
    for d in &prj.property_db.properties {
        read.push((Use::item("property", &d.key), classes_of(d), d.format.text.clone()));
    }
    for p in &prj.parts {
        let rule = PropDef { class: ObjectClass::Device, ..Default::default() };
        read.push((Use::object(Object::Part(p.number.clone()), &p.number), classes_of(&rule), p.variant_rule.clone()));
    }
    read.retain(|(_, _, text)| !text.trim().is_empty());
    read.into_iter().flat_map(|(place, classes, text)| user_properties_in(prj, &classes, &text).into_iter().map(move |id| (place.clone(), id))).collect()
}

/// A text that names a property, in lower case, with the longer names of others that begin with it: `user.area` is not
/// named by `user.area.net`.
struct Name {
    text: String,
    longer: Vec<String>,
}

struct Finder<'a> {
    prj: &'a Project,
    /// The names of each user defined property, in the order of the definitions.
    names: Vec<Vec<Name>>,
    /// The length of the shortest name.
    shortest: usize,
    /// The properties the texts read so far name.
    known: HashMap<String, Vec<usize>>,
    found: Vec<Vec<Use>>,
}

fn json(item: &impl Serialize) -> Result<Value, String> {
    serde_json::to_value(item).map_err(|e| e.to_string())
}

impl<'a> Finder<'a> {
    fn new(prj: &'a Project) -> Finder<'a> {
        let own = &prj.property_db.properties;
        let named = |d: &PropDef| [d.key.to_lowercase(), super::placeholder(&d.key).to_lowercase()];
        let all: BTreeSet<String> = properties::all_defs(prj).flat_map(named).collect();
        let name = |text: String| Name { longer: all.iter().filter(|n| n.len() > text.len() && n.starts_with(&text)).cloned().collect(), text };
        let names: Vec<Vec<Name>> = own
            .iter()
            .map(|d| {
                let id = (!d.id.is_none()).then(|| d.id.to_string());
                named(d).into_iter().chain(id).map(name).collect()
            })
            .collect();
        let shortest = names.iter().flatten().map(|n| n.text.len()).min().unwrap_or(0);
        Finder { prj, shortest, known: HashMap::new(), found: vec![Vec::new(); own.len()], names }
    }

    fn names_in(&self, text: &str) -> Vec<usize> {
        let text = text.to_lowercase();
        let named = |n: &Name| places(&text, &n.text, false).any(|at| !n.longer.iter().any(|l| places(&text[at..], l, false).next() == Some(0)));
        (0..self.names.len()).filter(|&i| self.names[i].iter().any(named)).collect()
    }

    /// Adds the properties `text` names to `hits`.
    fn text(&mut self, text: &str, hits: &mut BTreeSet<usize>) {
        if text.len() < self.shortest {
            return;
        }
        if let Some(named) = self.known.get(text) {
            hits.extend(named);
            return;
        }
        let mut named = self.names_in(text);
        if text.contains('\\') {
            named.extend(self.names_in(&unescaped(text)));
        }
        hits.extend(&named);
        // The long ones are contents, which do not come twice.
        if text.len() < 200 {
            self.known.insert(text.to_string(), named);
        }
    }

    fn read(&mut self, v: &Value, hits: &mut BTreeSet<usize>) {
        match v {
            Value::String(s) => self.text(s, hits),
            Value::Array(a) => a.iter().for_each(|v| self.read(v, hits)),
            Value::Object(m) => m.iter().for_each(|(k, v)| {
                self.text(k, hits);
                self.read(v, hits);
            }),
            _ => {}
        }
    }

    fn add(&mut self, hits: &BTreeSet<usize>, place: impl FnOnce() -> Use) {
        if hits.is_empty() {
            return;
        }
        let place = place();
        // Every object but a part is read once; the lists of the others are short.
        let once = matches!(&place.user, User::Object(o) if !matches!(o, Object::Part(_)));
        for &i in hits {
            if once || !self.found[i].contains(&place) {
                self.found[i].push(place.clone());
            }
        }
    }

    /// Adds the place of `item` to the properties it names and those of `hits`.
    fn note(&mut self, item: &impl Serialize, mut hits: BTreeSet<usize>, place: impl FnOnce() -> Use) -> Result<(), String> {
        self.read(&json(item)?, &mut hits);
        self.add(&hits, place);
        Ok(())
    }

    /// The project, pages, functions, devices and cables: their values, the property texts placed on them and the texts
    /// that name a property.
    fn objects(&mut self) -> Result<(), String> {
        let prj = self.prj;
        let own: HashMap<PropId, usize> = prj.property_db.properties.iter().enumerate().filter(|(_, d)| !d.id.is_none()).map(|(i, d)| (d.id, i)).collect();
        let mut rows = prj.property_rows.by_object(|id| own.contains_key(&id));
        let mut values = |id: u64| -> BTreeSet<usize> { rows.remove(&id).into_iter().flatten().map(|p| own[&p]).collect() };
        let hits = values(0);
        self.note(&prj.info, hits, || Use::object(Object::Project, ""))?;
        for pg in prj.pages.iter() {
            let place = prj.page_full_name(pg);
            let mut page = json(pg)?;
            let mut hits = values(pg.id);
            // The symbols are objects of their own; the rest of the page is the page's.
            let symbols = page.get_mut("symbols").map(Value::take);
            match &symbols {
                Some(Value::Array(all)) if all.len() == pg.symbols.len() => {
                    for (s, v) in pg.symbols.iter().zip(all) {
                        let mut hits = values(s.id);
                        self.read(v, &mut hits);
                        self.add(&hits, || Use::object(Object::Function(s.id), symbol_name(prj, s, &place)));
                    }
                }
                Some(other) => self.read(other, &mut hits),
                None => {}
            }
            self.read(&page, &mut hits);
            self.add(&hits, || Use::object(Object::Page(pg.id), place.clone()));
        }
        let tags: BTreeSet<&String> = prj.devices.keys().chain(prj.names.keys()).collect();
        for tag in tags {
            let mut hits = prj.device_id(tag).map(&mut values).unwrap_or_default();
            if let Some(d) = prj.devices.get(tag) {
                self.read(&json(d)?, &mut hits);
            }
            self.add(&hits, || Use::object(Object::Device(tag.clone()), tag));
        }
        for c in &prj.cables {
            let hits = values(c.id);
            self.note(c, hits, || Use::object(Object::Cable(c.tag.clone()), &c.tag))?;
        }
        for p in &prj.parts {
            self.note(p, BTreeSet::new(), || Use::object(Object::Part(p.number.clone()), &p.number))?;
        }
        // The values left are of functions that are switched off.
        for (_, props) in rows {
            let hits = props.into_iter().map(|p| own[&p]).collect();
            self.add(&hits, || Use { user: User::SwitchedOff, name: String::new() });
        }
        Ok(())
    }

    /// The library items of the project and of its standards, and all formats.
    fn items(&mut self) -> Result<(), String> {
        let prj = self.prj;
        let own = &prj.property_db.properties;
        for item in items(prj)? {
            let mut hits = BTreeSet::new();
            self.read(&item.definition, &mut hits);
            // A definition does not use itself.
            hits.retain(|&i| item.kind != "property" || own[i].key != item.key);
            self.add(&hits, || Use::item(item.kind, &item.key));
        }
        for s in &prj.property_db.schemes {
            self.note(s, BTreeSet::new(), || Use::item("property_scheme", &s.name))?;
        }
        for (standard, held) in &prj.standards.libraries {
            self.note(held, BTreeSet::new(), || Use { user: User::Standard, name: standard.clone() })?;
        }
        for (place, id) in formats(prj) {
            let itself = |d: &PropDef| place.user == User::Item("property") && place.name == d.key;
            let hits = own.iter().enumerate().filter(|(_, d)| d.id == id && !itself(d)).map(|(i, _)| i).collect();
            self.add(&hits, || place.clone());
        }
        Ok(())
    }

    /// Every field of the project not read yet, by its name in the file.
    fn settings(&mut self) -> Result<(), String> {
        let prj = self.prj;
        self.note(&prj.property_db.project_defaults, BTreeSet::new(), || Use { user: User::ProjectValues, name: String::new() })?;
        let mut rest = prj.without_pages();
        without_items(&mut rest);
        rest.info = Default::default();
        rest.devices = Default::default();
        rest.cables.clear();
        rest.parts.clear();
        rest.revisions.clear();
        rest.property_rows = Default::default();
        rest.property_db.schemes.clear();
        rest.property_db.project_defaults.clear();
        rest.standards.libraries.clear();
        if let Value::Object(fields) = json(&rest)? {
            for (field, v) in fields {
                let mut hits = BTreeSet::new();
                self.read(&v, &mut hits);
                self.add(&hits, || Use { user: User::Settings, name: field });
            }
        }
        Ok(())
    }

    /// The pages of the revisions, which are drawn with the definitions of today, and the projects kept with them.
    fn revisions(&mut self) -> Result<(), String> {
        let prj = self.prj;
        for r in &prj.revisions {
            let mut texts = Texts::default();
            r.pages.0.iter().try_for_each(|pg| texts.of(pg))?;
            texts.project(&r.project.0)?;
            let mut hits = BTreeSet::new();
            texts.0.iter().for_each(|t| self.text(t, &mut hits));
            self.add(&hits, || Use { user: User::Revision, name: r.name.clone() });
        }
        Ok(())
    }
}

/// The device tag of a symbol, or what it is, and its page.
fn symbol_name(prj: &Project, s: &SymbolInst, page: &str) -> String {
    let what = if s.tag.is_empty() { prj.symbol(&s.sym).map_or_else(|| s.sym.to_string(), |d| tr(d.name).to_string()) } else { s.tag.clone() };
    format!("{what} ({page})")
}

#[cfg(test)]
mod tests;
