//! The class of a part in a classification system (ECLASS, ETIM, the one of a company) and the tree it is chosen
//! from (roadmap F13.14). The program has no tree of its own, as the data of such systems is licensed: a tree is read
//! from a file of the user, a CSV list ([`ClassTree::from_csv`]) or the classification system a BMEcat catalog brings
//! along ([`ClassTree::from_catalog`]).

use crate::xml::Element;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Most classes of a tree, levels of it, bytes of a code, a name or the name of a system, and bytes of a file.
pub const MAX_CLASSES: usize = 200_000;
pub const MAX_LEVELS: usize = 32;
pub const MAX_TEXT: usize = 500;
pub const MAX_FILE: usize = 64 << 20;

/// The class of a part.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartClass {
    /// The classification system with its version, as the source writes it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub system: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,
    /// The name of the class, kept beside the code: the tree is not stored with the part.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
}

impl PartClass {
    pub fn is_empty(&self) -> bool {
        self.system.is_empty() && self.code.is_empty() && self.name.is_empty()
    }
}

/// A code as it is compared: `12-34-56` is `123456`.
pub fn code_key(code: &str) -> String {
    code.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_uppercase).collect()
}

/// A class of a tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Class {
    pub code: String,
    pub name: String,
    parent: Option<usize>,
    /// The classes below it, by their place in the tree ([`ClassTree::at`]).
    pub children: Vec<usize>,
}

/// The classes of a classification system. Every class has at most one parent and none is below itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClassTree {
    pub system: String,
    classes: Vec<Class>,
    /// The classes without a parent.
    pub roots: Vec<usize>,
    by_code: HashMap<String, usize>,
}

/// A line of a source: code, name and the code of the parent, empty at the top.
struct Row {
    code: String,
    name: String,
    parent: String,
}

impl ClassTree {
    /// The tree in the text of a file: a BMEcat catalog or a CSV list.
    pub fn from_text(text: &str) -> Result<ClassTree, String> {
        if text.len() > MAX_FILE {
            return Err(format!("the file is larger than {} MB", MAX_FILE >> 20));
        }
        if crate::is_bmecat(text) {
            let root = crate::xml::parse(text)?;
            return ClassTree::from_catalog(&root, "")?.ok_or_else(|| "the catalog has no classification system with classes".to_string());
        }
        ClassTree::from_csv(text)
    }

    /// The tree of a CSV list with a heading: the columns `code` and `name`, and for the place in the tree `parent`
    /// (the code of the class above) or `level` (1 at the top, the classes below follow their class). `system`, if
    /// there is one, names the classification system.
    pub fn from_csv(text: &str) -> Result<ClassTree, String> {
        let rows = crate::parse_csv(text.trim_start_matches('\u{feff}'));
        let Some((heading, data)) = rows.split_first() else { return Err("the file is empty".into()) };
        let column = |name: &str| heading.iter().position(|h| h.trim().eq_ignore_ascii_case(name));
        let (Some(code), Some(name)) = (column("code"), column("name")) else { return Err("the columns code and name are needed".into()) };
        let (parent, level, system) = (column("parent"), column("level"), column("system"));
        if data.len() > MAX_CLASSES {
            return Err(format!("more than {MAX_CLASSES} classes"));
        }
        let cell = |row: &[String], at: Option<usize>| at.and_then(|i| row.get(i)).map(|c| c.trim().to_string()).unwrap_or_default();
        // The classes above the current line, with their levels.
        let mut above: Vec<(u32, String)> = Vec::new();
        let mut out = Vec::new();
        for row in data {
            let code = cell(row, Some(code));
            if code.is_empty() {
                continue;
            }
            let parent = match (parent, level) {
                (None, Some(_)) => {
                    let own: u32 = cell(row, level).parse().map_err(|_| format!("class {}: the level is no number", short(&code)))?;
                    while above.last().is_some_and(|(l, _)| *l >= own) {
                        above.pop();
                    }
                    let parent = above.last().map(|(_, c)| c.clone()).unwrap_or_default();
                    above.push((own, code.clone()));
                    parent
                }
                _ => cell(row, parent),
            };
            out.push(Row { code, name: cell(row, Some(name)), parent });
        }
        ClassTree::build(data.first().map(|row| cell(row, system)).unwrap_or_default(), out)
    }

    /// The tree of the classification system a BMEcat document has (`CLASSIFICATION_SYSTEM`): the first whose name
    /// begins with `system`, else the first. None without one.
    pub fn from_catalog(root: &Element, system: &str) -> Result<Option<ClassTree>, String> {
        let mut systems = Vec::new();
        root.descendants("CLASSIFICATION_SYSTEM", &mut systems);
        let read = systems.into_iter().map(|s| {
            let mut groups = Vec::new();
            s.descendants("CLASSIFICATION_GROUP", &mut groups);
            (system_name(s), groups)
        });
        let found: Vec<(String, Vec<&Element>)> = read.filter(|(_, groups)| !groups.is_empty()).collect();
        let Some((name, groups)) = found.iter().find(|(name, _)| in_system(name, system)).or(found.first()) else { return Ok(None) };
        let rows = groups.iter().map(|g| Row {
            code: g.text_of("CLASSIFICATION_GROUP_ID").to_string(),
            name: g.text_of("CLASSIFICATION_GROUP_NAME").to_string(),
            parent: g.text_of("CLASSIFICATION_GROUP_PARENT_ID").to_string(),
        });
        ClassTree::build(name.clone(), rows.filter(|r| !r.code.is_empty()).collect()).map(Some)
    }

    /// A class whose parent is not in `rows` is one of the top.
    fn build(system: String, rows: Vec<Row>) -> Result<ClassTree, String> {
        if rows.is_empty() {
            return Err("there are no classes".into());
        }
        if rows.len() > MAX_CLASSES {
            return Err(format!("more than {MAX_CLASSES} classes"));
        }
        let mut by_code = HashMap::with_capacity(rows.len());
        for (i, row) in rows.iter().enumerate() {
            if row.code.len().max(row.name.len()).max(system.len()) > MAX_TEXT {
                return Err(format!("class {}: a text is longer than {MAX_TEXT} bytes", short(&row.code)));
            }
            let key = code_key(&row.code);
            if key.is_empty() {
                return Err(format!("class {}: the code has no letter or digit", row.code));
            }
            if by_code.insert(key, i).is_some() {
                return Err(format!("class {} is given twice", row.code));
            }
        }
        let parents: Vec<Option<usize>> = rows.iter().map(|row| by_code.get(&code_key(&row.parent)).copied()).collect();
        let mut classes: Vec<Class> = rows.into_iter().zip(&parents).map(|(row, parent)| Class { code: row.code, name: row.name, parent: *parent, children: Vec::new() }).collect();
        let mut roots = Vec::new();
        for (i, parent) in parents.iter().enumerate() {
            match parent {
                Some(p) => classes[*p].children.push(i),
                None => roots.push(i),
            }
        }
        // From the top down, level by level: what is not reached is below itself.
        let (mut level, mut reached, mut levels) = (roots.clone(), 0, 0);
        while !level.is_empty() {
            (reached, levels) = (reached + level.len(), levels + 1);
            if levels > MAX_LEVELS {
                return Err(format!("the classes are deeper than {MAX_LEVELS} levels"));
            }
            level = level.iter().flat_map(|i| classes[*i].children.iter().copied()).collect();
        }
        if reached < classes.len() {
            return Err("a class is above itself".into());
        }
        Ok(ClassTree { system, classes, roots, by_code })
    }

    pub fn len(&self) -> usize {
        self.classes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.classes.is_empty()
    }

    /// The class at a place of [`ClassTree::roots`] or [`Class::children`].
    pub fn at(&self, i: usize) -> Option<&Class> {
        self.classes.get(i)
    }

    /// The place of the class `code`, however it is written ([`code_key`]).
    pub fn find(&self, code: &str) -> Option<usize> {
        self.by_code.get(&code_key(code)).copied()
    }

    /// The class at `i` and those above it, the top one first.
    pub fn path(&self, i: usize) -> Vec<&Class> {
        let mut out: Vec<&Class> = std::iter::successors(self.at(i), |c| self.at(c.parent?)).collect();
        out.reverse();
        out
    }

    /// The places of the classes with `text` in their code or name, without regard to case.
    pub fn search<'a>(&'a self, text: &str) -> impl Iterator<Item = usize> + 'a {
        let (text, key) = (text.trim().to_lowercase(), code_key(text));
        let fits = move |c: &Class| c.name.to_lowercase().contains(&text) || (!key.is_empty() && code_key(&c.code).starts_with(&key));
        self.classes.iter().enumerate().filter(move |(_, c)| fits(c)).map(|(i, _)| i)
    }

    /// The class at `i` as a part keeps it.
    pub fn class(&self, i: usize) -> Option<PartClass> {
        self.at(i).map(|c| PartClass { system: self.system.clone(), code: c.code.clone(), name: c.name.clone() })
    }
}

/// The beginning of a code for a message.
fn short(code: &str) -> String {
    code.chars().take(40).collect()
}

/// Whether the system `name` is the one meant by `wanted`, the beginning of its name (ECLASS is also written with an
/// `@`); nothing wanted is every one.
pub fn in_system(name: &str, wanted: &str) -> bool {
    let key = |s: &str| code_key(&s.replace('@', "a"));
    key(name).starts_with(&key(wanted))
}

/// The name of a classification system with its version, as the products of the catalog name it (`SYS-1.0`).
fn system_name(system: &Element) -> String {
    let (name, version) = (system.text_of("CLASSIFICATION_SYSTEM_NAME"), system.text_of("CLASSIFICATION_SYSTEM_VERSION"));
    if version.is_empty() || name.contains(version) { name.to_string() } else { format!("{name}-{version}") }
}

#[cfg(test)]
mod tests;
