//! What two records of the same part differ in, field by field, and a part that takes some of the
//! fields of another: the copy of a part in a project and its record in the parts database.

use crate::Part;
use serde_json::{Map, Value};
use std::collections::BTreeSet;

/// What no user compares: the number both have, and the bookkeeping of the database, which
/// follows when a field is taken.
const KEPT_APART: [&str; 3] = ["number", "revision", "modified"];

/// A field two records differ in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    /// Name of the field as in the part files (`description`, `width`).
    pub field: String,
    /// The values to read: a list or a model as the number of its entries.
    pub old: String,
    pub new: String,
}

fn fields(p: &Part) -> Map<String, Value> {
    match serde_json::to_value(p) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// A value to read: texts and numbers as they are, short lists of them joined, the rest counted.
fn shown(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(t)) => t.clone(),
        Some(Value::Array(a)) if a.iter().all(Value::is_string) => a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        Some(Value::Array(a)) => format!("[{}]", a.len()),
        Some(Value::Object(o)) => format!("{{{}}}", o.len()),
        Some(v) => v.to_string(),
    }
}

/// The fields `old` and `new` differ in, by name.
pub fn differences(old: &Part, new: &Part) -> Vec<Difference> {
    if old == new {
        return Vec::new();
    }
    let (a, b) = (fields(old), fields(new));
    // The files leave out a default: `sample` tells what a missing field says.
    let sample = fields(&Part::default());
    let value = |of: &Map<String, Value>, k: &str| of.get(k).or_else(|| sample.get(k)).cloned();
    let names: BTreeSet<&String> = a.keys().chain(b.keys()).filter(|k| !KEPT_APART.contains(&k.as_str())).collect();
    names
        .into_iter()
        .filter_map(|k| {
            let (x, y) = (value(&a, k), value(&b, k));
            (x != y).then(|| Difference { field: k.clone(), old: shown(x.as_ref()), new: shown(y.as_ref()) })
        })
        .collect()
}

/// `old` with the fields `take` of `new`; a field neither has is passed over.
pub fn taken(old: &Part, new: &Part, take: &BTreeSet<String>) -> Part {
    let (mut a, b) = (fields(old), fields(new));
    let names: BTreeSet<String> = a.keys().chain(b.keys()).filter(|k| take.contains(*k) && !KEPT_APART.contains(&k.as_str())).cloned().collect();
    if names.is_empty() {
        return old.clone();
    }
    for k in names.iter().map(String::as_str).chain(["revision", "modified"]) {
        match b.get(k) {
            Some(v) => _ = a.insert(k.to_string(), v.clone()),
            None => _ = a.remove(k),
        }
    }
    serde_json::from_value(Value::Object(a)).unwrap_or_else(|_| old.clone())
}

#[cfg(test)]
mod tests;
