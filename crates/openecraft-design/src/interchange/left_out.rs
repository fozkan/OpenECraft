//! What an import of a whole project left out, entry by entry: the importer keeps the list
//! in the project ([`keep`], a record of `Project::import_sources`), so that it can be worked
//! through later, and the report `import_report` shows it ([`table`]). The entries hold the
//! texts of the file; what is shown of the program itself comes from [`Kind`] and is
//! translated when the table is made.

use crate::model::Project;
use crate::table::Table;
use openecraft_i18n::{lang, tr, tr_const, translation};
use openecraft_parts::Shared;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The record of `Project::import_sources` that holds the list.
pub const SOURCE: &str = "import_report";

/// What an entry is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A page made from the project (an overview).
    GeneratedPage,
    /// A page of the panel layout or a view of a model.
    LayoutPage,
    /// A page of another type.
    OtherPage,
    /// A page whose record is damaged or could not be drawn.
    UnreadablePage,
    /// A placed symbol nothing could be drawn for.
    Symbol,
    /// A function the file draws nothing for.
    Function,
    /// A device whose tag was not given.
    Tag,
    Cable,
    ConnectionPoint,
    PotentialPoint,
    ShieldPoint,
    Placeholder,
    /// A connection inside a device that passes a potential on.
    Transfer,
    /// A property the import does not read.
    Property,
    /// A drawing element (a colour, a picture, the place of a property text).
    Drawing,
    /// A record of the file, also one of a kind a newer version lists.
    #[default]
    #[serde(other)]
    Record,
}

impl Kind {
    /// The English name, a key of the catalog.
    pub fn title(self) -> &'static str {
        match self {
            Kind::GeneratedPage => tr_const!("Generated page"),
            Kind::LayoutPage => tr_const!("Panel layout or model view page"),
            Kind::OtherPage => tr_const!("Page of another type"),
            Kind::UnreadablePage => tr_const!("Page that could not be read"),
            Kind::Symbol => tr_const!("Symbol without a drawing"),
            Kind::Function => tr_const!("Function without a drawing"),
            Kind::Tag => tr_const!("Device left without its tag"),
            Kind::Cable => tr_const!("Cable not imported"),
            Kind::ConnectionPoint => tr_const!("Connection definition point"),
            Kind::PotentialPoint => tr_const!("Potential connection point"),
            Kind::ShieldPoint => tr_const!("Shield connection point"),
            Kind::Placeholder => tr_const!("Placeholder object"),
            Kind::Transfer => tr_const!("Potential transfer in a device"),
            Kind::Property => tr_const!("Property not read"),
            Kind::Drawing => tr_const!("Drawing element"),
            Kind::Record => tr_const!("Record of the file"),
        }
    }
}

/// One thing the import left out, or several of the same kind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub kind: Kind,
    /// The page of the project it is on, by its ID; 0 when it is on none.
    #[serde(skip_serializing_if = "none")]
    pub page: u64,
    /// The name of that page, or of the page left out, at the import.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub page_name: String,
    /// What it is: the designation, the symbol, the number of the property.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub item: String,
    /// The English name of `item` when the program knows it, a key of the catalog.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// What the file says about it, for a property the first value.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub value: String,
    /// Its ID in the file, the first of several.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub object: String,
    /// How many there are; 0 when the import did not count them.
    pub count: usize,
}

fn none(id: &u64) -> bool {
    *id == 0
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    system: String,
    entries: Vec<Entry>,
}

/// Keeps the list of the import from `system` in the project, instead of an earlier one; an
/// empty list keeps none.
pub fn keep(project: &mut Project, system: &str, entries: Vec<Entry>) {
    if entries.is_empty() {
        project.import_sources.remove(SOURCE);
    } else if let Ok(value) = serde_json::to_value(Stored { system: system.into(), entries }) {
        project.import_sources.insert(SOURCE.into(), Shared::new(value));
    }
}

/// The system and the entries of the list the project keeps.
pub fn kept(project: &Project) -> (String, Vec<Entry>) {
    let stored = project.import_sources.get(SOURCE).and_then(|v| Stored::deserialize(&**v).ok()).unwrap_or_default();
    (stored.system, stored.entries)
}

/// The list as a report. A row goes to its object when the import kept the object's ID as a
/// foreign key and it is still there, else to its page.
pub fn table(project: &Project) -> Table {
    let mut table = Table::with_widths(&[
        (tr_const!("Page"), 0.8),
        (tr_const!("Not imported"), 2.0),
        (tr_const!("Object"), 2.0),
        (tr_const!("Value"), 2.5),
        (tr_const!("Count"), 0.6),
        (tr_const!("ID in the file"), 1.0),
    ]);
    let (system, entries) = kept(project);
    if entries.is_empty() {
        return table;
    }
    let pages: HashMap<u64, usize> = project.pages.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
    let symbols: HashMap<u64, usize> = project.pages.iter().enumerate().flat_map(|(i, p)| p.symbols.iter().map(move |s| (s.id, i))).collect();
    for e in entries {
        let page = pages.get(&e.page).copied();
        let name = page.map_or(e.page_name, |i| project.pages[i].name.clone());
        let known = translation(&e.name, lang()).unwrap_or(&e.name);
        let item = match (known.is_empty(), e.item.is_empty()) {
            (true, _) => e.item,
            (false, true) => known.to_string(),
            (false, false) => format!("{known} ({})", e.item),
        };
        let target = page.map(|i| {
            let object = project.foreign_keys.object(&system, &e.object).filter(|id| symbols.get(id) == Some(&i));
            (i, object.unwrap_or_default())
        });
        let count = if e.count == 0 { String::new() } else { e.count.to_string() };
        table.push(vec![name, tr(e.kind.title()).to_string(), item, e.value, count, e.object], target);
    }
    table
}

#[cfg(test)]
mod tests;
