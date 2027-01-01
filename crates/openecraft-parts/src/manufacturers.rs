//! The manufacturers of a parts database, each with its short name (`SIE`, the code of EPLAN
//! files and part numbers) and its long name (`Siemens`): the built-in table
//! ([`MANUFACTURERS`]) with the changes of the user. Only the changes are stored, so a later
//! version of the built-in table reaches every database.

use crate::tidy::{key, ALIASES, MANUFACTURERS};
use crate::Part;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The changes as they are stored: the long name by the short name, none for a built-in entry
/// that was removed (`{ "ACME": "Acme Controls", "GE": null }`).
type Changes = BTreeMap<String, Option<String>>;

/// The built-in table without changes.
pub static BUILT_IN: Manufacturers = Manufacturers { changes: BTreeMap::new(), renamed: Vec::new() };

/// Most changes of a list a parts server keeps, and most bytes of a short or long name in it.
pub const MAX_CHANGES: usize = 1000;
pub const MAX_NAME: usize = 200;

/// The built-in table with the changes of the user.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "Changes", into = "Changes")]
pub struct Manufacturers {
    changes: Changes,
    /// The built-in names of the entries whose long name was only written differently
    /// (`Siemens` → `Siemens AG`), with their short names: parts carry the built-in name still.
    /// An entry whose short name went to another manufacturer is none of them.
    renamed: Vec<(&'static str, String)>,
}

/// Why an entry is refused.
#[derive(Clone, Debug, PartialEq)]
pub enum Refused {
    NoCode,
    NoName,
    /// The short name is that of another entry: its long name.
    Taken(String),
}

/// Whether two texts are the same without regard to case.
fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || !a.is_ascii() && a.to_lowercase() == b.to_lowercase()
}

fn built_in(code: &str) -> Option<(&'static str, &'static str)> {
    MANUFACTURERS.iter().copied().find(|(c, _)| same(c, code))
}

impl From<Changes> for Manufacturers {
    /// Entries without a short or a long name (a file edited by hand) are left out.
    fn from(changes: Changes) -> Self {
        let mut out = Manufacturers::default();
        for (code, name) in changes {
            let (code, name) = (code.trim(), name.as_deref().map(str::trim));
            if !code.is_empty() && name != Some("") {
                out.change_entry(code, Some(name));
            }
        }
        out.find_renamed();
        out
    }
}

impl From<Manufacturers> for Changes {
    fn from(m: Manufacturers) -> Self {
        m.changes
    }
}

impl Manufacturers {
    /// Whether it is the built-in table without a change.
    pub fn is_built_in(&self) -> bool {
        self.changes.is_empty()
    }

    fn change(&self, code: &str) -> Option<(&str, Option<&str>)> {
        self.changes.iter().find(|(c, _)| same(c, code)).map(|(c, n)| (c.as_str(), n.as_deref()))
    }

    /// Whether the entry `code` is the user's: added, or a changed built-in one.
    pub fn is_own(&self, code: &str) -> bool {
        self.change(code).is_some()
    }

    /// The entries (short name, long name), the user's first.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        let own = self.changes.iter().filter_map(|(c, n)| Some((c.as_str(), n.as_deref()?)));
        own.chain(MANUFACTURERS.iter().copied().filter(|(c, _)| self.change(c).is_none()))
    }

    /// Adds an entry, or changes the entry `old`. Parts stay as they are stored.
    pub fn set(&mut self, old: Option<&str>, code: &str, name: &str) -> Result<(), Refused> {
        let (code, name) = (code.trim(), name.trim());
        if code.is_empty() {
            return Err(Refused::NoCode);
        }
        if name.is_empty() {
            return Err(Refused::NoName);
        }
        if let Some(taken) = self.name(code).filter(|_| !old.is_some_and(|old| same(old, code))) {
            return Err(Refused::Taken(taken.to_string()));
        }
        if let Some(old) = old {
            self.remove(old);
        }
        self.put(code, Some(Some(name)));
        Ok(())
    }

    /// Removes an entry. Parts stay as they are stored.
    pub fn remove(&mut self, code: &str) {
        self.put(code, built_in(code).map(|_| None));
    }

    /// Replaces the change of `code`; none: the built-in entry again, if there is one.
    fn put(&mut self, code: &str, change: Option<Option<&str>>) {
        self.change_entry(code, change);
        self.find_renamed();
    }

    /// [`Manufacturers::put`]; the caller calls [`Manufacturers::find_renamed`] after the last one.
    fn change_entry(&mut self, code: &str, change: Option<Option<&str>>) {
        self.changes.retain(|c, _| !same(c, code));
        if let Some(name) = change.filter(|name| name.is_none() || built_in(code) != name.map(|n| (code, n))) {
            self.changes.insert(code.to_string(), name.map(str::to_string));
        }
    }

    fn find_renamed(&mut self) {
        let renamed = |(code, name): (&String, &Option<String>)| {
            let (_, before) = built_in(code)?;
            let (a, b) = (key(before), key(name.as_deref()?));
            (!b.is_empty() && (a.contains(&b) || b.contains(&a))).then(|| (before, code.clone()))
        };
        self.renamed = self.changes.iter().filter_map(renamed).collect();
    }

    /// Takes over what changed from `before` to `after`, the other entries stay: two editors
    /// that change the list of one parts folder keep the entries of both.
    pub fn take_changes(&mut self, before: &Manufacturers, after: &Manufacturers) {
        for code in before.changes.keys().chain(after.changes.keys()) {
            let now = after.change(code);
            if before.change(code) != now {
                self.change_entry(now.map_or(code, |(c, _)| c), now.map(|(_, name)| name));
            }
        }
        self.find_renamed();
    }

    /// The changes that are others in `other`, or none there.
    pub(crate) fn unlike(&self, other: &Manufacturers) -> Manufacturers {
        self.changes.iter().filter(|(c, _)| self.change(c) != other.change(c)).map(|(c, n)| (c.clone(), n.clone())).collect::<Changes>().into()
    }

    /// Whether a parts server keeps the list: at most [`MAX_CHANGES`] changes, their names of
    /// at most [`MAX_NAME`] bytes without control characters.
    pub fn storable(&self) -> bool {
        let fits = |text: &str| text.len() <= MAX_NAME && !text.chars().any(char::is_control);
        self.changes.len() <= MAX_CHANGES && self.changes.iter().all(|(c, n)| fits(c) && n.as_deref().is_none_or(fits))
    }

    /// Whether `text` (in lower case) is in a name of an entry the user added, changed or deleted.
    pub fn changed_contains(&self, text: &str) -> bool {
        self.changes.iter().any(|(c, n)| c.to_lowercase().contains(text) || n.as_deref().is_some_and(|n| n.to_lowercase().contains(text)))
    }

    /// The long name of a short name (`SIE` → `Siemens`).
    pub fn name(&self, code: &str) -> Option<&str> {
        let code = code.trim();
        match self.change(code) {
            Some((_, name)) => name,
            None => built_in(code).map(|(_, name)| name),
        }
    }

    /// The short name of a manufacturer given by its short name, its long name or another
    /// spelling (`Siemens`, `PHOENIX-CONTACT`, `Weidmüller`); none for an unknown one.
    pub fn code(&self, text: &str) -> Option<&str> {
        let k = key(text);
        if k.is_empty() {
            return None;
        }
        let exact = || self.entries().find(|(c, _)| same(c, text.trim()));
        let spelled = || self.entries().find(|(c, n)| key(c) == k || key(n) == k);
        let renamed = || self.renamed.iter().find(|(n, _)| key(n) == k).map(|(_, c)| c.as_str());
        // Another spelling names the built-in manufacturer, not one its short name went to.
        let alias = || {
            let (_, code) = ALIASES.iter().find(|(a, _)| key(a) == k)?;
            match self.change(code) {
                None => Some(*code),
                Some(_) => self.renamed.iter().find(|(_, c)| same(c, code)).map(|(_, c)| c.as_str()),
            }
        };
        exact().or_else(spelled).map(|(c, _)| c).or_else(renamed).or_else(alias)
    }

    /// The long name of a manufacturer given as for [`Manufacturers::code`].
    pub fn known(&self, text: &str) -> Option<&str> {
        self.code(text).and_then(|code| self.name(code))
    }

    /// The manufacturer as filters show and compare it: the long name of a short name, the new
    /// long name of a renamed built-in entry, any other text as it is.
    pub fn shown<'a>(&'a self, text: &'a str) -> &'a str {
        let renamed = || self.renamed.iter().find(|(n, _)| same(n, text.trim())).and_then(|(_, code)| self.name(code));
        self.name(text).or_else(renamed).unwrap_or(text)
    }

    /// The other way a manufacturer is written: the long name of a short name, the short name
    /// of a long name.
    pub fn other(&self, text: &str) -> Option<&str> {
        let text = text.trim();
        let own = || self.changes.iter().find(|(_, n)| n.as_deref().is_some_and(|n| same(n, text))).map(|(c, _)| c.as_str());
        let table = || MANUFACTURERS.iter().copied().find(|(c, n)| same(n, text) && self.change(c).is_none()).map(|(c, _)| c);
        self.name(text).or_else(own).or_else(table)
    }

    /// Writes the long names of the manufacturer and the supplier of an imported part.
    pub fn enter(&self, part: &mut Part) {
        for field in [&mut part.manufacturer, &mut part.supplier] {
            if let Some(name) = self.known(field).filter(|name| name != field) {
                *field = name.to_string();
            }
        }
    }
}

#[cfg(test)]
mod tests;
