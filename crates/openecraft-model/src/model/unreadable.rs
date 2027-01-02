//! Numbers no file can hold in a project: NaN and infinity, which JSON writes as `null`, and a `null` or a number too large
//! that a file has in their place. Reading names the place; writing refuses them, so that no save makes a file that cannot
//! be opened again.
//!
//! The few numbers where 0 says "unknown" and nothing is worked out from it but a sum of money ([`UNKNOWN_AS_ZERO`]) are
//! read and written as 0 instead.

use super::Project;
use crate::finite::first_not_finite;
use openecraft_i18n::tr_fmt;
use serde_json::Value;
use std::borrow::Cow;

/// Fields read as 0 where a file holds no number: prices and the time a machine took (0: unknown). `*` is any place of a
/// list or key of a map. [`written`] writes the same ones.
const UNKNOWN_AS_ZERO: [&[&str]; 3] = [&["parts", "*", "price"], &["parts", "*", "prices", "*", "price"], &["layout", "manufacturing", "feedback", "*", "time"]];

/// The project as it is written: the fields of [`UNKNOWN_AS_ZERO`] that are not finite are 0.
pub fn written(prj: &Project) -> Cow<'_, Project> {
    let odd_part = |p: &super::Part| !p.price.is_finite() || p.prices.values().any(|p| !p.price.is_finite());
    let odd_time = |f: &super::manufacturing::Feedback| !f.time.is_finite();
    if !prj.parts.iter().any(odd_part) && !prj.layout.manufacturing.feedback.iter().any(odd_time) {
        return Cow::Borrowed(prj);
    }
    let mut prj = prj.clone();
    let zero = |v: &mut f32| {
        if !v.is_finite() {
            *v = 0.0;
        }
    };
    for at in 0..prj.parts.len() {
        if odd_part(&prj.parts[at]) {
            let part = &mut prj.parts[at];
            zero(&mut part.price);
            part.prices.values_mut().for_each(|p| zero(&mut p.price));
        }
    }
    prj.layout.manufacturing.feedback.iter_mut().for_each(|f| zero(&mut f.time));
    Cow::Owned(prj)
}

/// Why `prj` is not written: the first number that is not finite with its place, for the user.
pub fn refused(prj: &Project) -> Option<String> {
    first_not_finite(prj).map(|path| not_written(prj, &path))
}

/// Why the project is not written, for the number at `path` of it ([`first_not_finite`]).
pub fn not_written(prj: &Project, path: &str) -> String {
    let value = serde_json::to_value(prj).unwrap_or_default();
    tr_fmt!("Not saved: {} is not a finite number, and a file with it could not be opened again. Correct the value, or save a copy without it (Rescue copy, rescue_project). The file is as it was before.", place(&value, path))
}

/// The text `json` of `prj` with a number too large for its field where one is not finite: a reader of JSON values takes it
/// as infinite.
pub(super) fn text_with_odd(prj: &Project, json: &str) -> Option<String> {
    let mut value: Value = serde_json::from_str(json).ok()?;
    let odd = crate::finite::all_not_finite_signed(prj);
    for (path, negative) in &odd {
        let at = steps(path).iter().try_fold(&mut value, |v, step| match step {
            Step::Index(i) => v.get_mut(*i),
            Step::Field(name) => v.get_mut(name.as_str()),
        })?;
        *at = Value::from(if *negative { -crate::finite::TOO_LARGE } else { crate::finite::TOO_LARGE });
    }
    let text = value.to_string();
    // One with a wider field would come back as a number like any other.
    let back = Project::from_json_with_odd(&text).ok()?;
    (crate::finite::all_not_finite_signed(&back) == odd).then_some(text)
}

/// The numbers that are not finite and that calculations take, by their places: everywhere but in what is only drawn, the
/// pictures of parts, the pages of switched-off options and the copies the revisions hold. Of the pages the scale, the symbols, the wires and what defines connections and cables.
pub fn calculated_with(prj: &Project) -> Vec<String> {
    use crate::finite::all_not_finite_beside;
    let sound = |p: &crate::geom::P| p.x.is_finite() && p.y.is_finite();
    let mut paths = all_not_finite_beside(prj, &["pages", "revisions", "model_options", "model_2d", "model_3d"]);
    for (i, pg) in prj.pages.iter().enumerate() {
        let mut odd = |found: bool, path: String| {
            if found {
                paths.push(format!("pages[{i}].{path}"));
            }
        };
        odd(!pg.scale.is_finite(), "scale".into());
        for (k, s) in pg.symbols.iter().enumerate() {
            odd(!sound(&s.pos), format!("symbols[{k}].pos"));
        }
        let mut within = |name: &str, paths: Vec<String>| paths.into_iter().for_each(|path| odd(true, format!("{name}{path}")));
        within("conn_defs", all_not_finite_beside(&pg.conn_defs, &[]));
        within("cable_defs", all_not_finite_beside(&pg.cable_defs, &[]));
        within("junctions", all_not_finite_beside(&pg.junctions, &[]));
        for (k, w) in pg.wires.iter().enumerate() {
            odd(!sound(&w.a) || !sound(&w.b) || w.bend.iter().flatten().any(|p| !sound(p)), format!("wires[{k}]"));
            odd(!w.length.is_finite(), format!("wires[{k}].length"));
        }
    }
    if paths.is_empty() {
        return paths;
    }
    let value = serde_json::to_value(prj).unwrap_or_default();
    paths.iter().map(|path| place(&value, path)).collect()
}

/// What the user is to know of the number at `path` of `prj` that a file holds too large for its field.
pub(super) fn too_large(prj: &Project, path: &str) -> String {
    let value = serde_json::to_value(prj).unwrap_or_default();
    tr_fmt!("The file holds a number that is too large for {}. Correct the value: until then what holds it cannot be saved.", place(&value, path))
}

/// Why the text of a project is not read: the place in it, if the reader got to one.
pub(super) struct NotRead {
    pub path: Option<String>,
    pub error: String,
}

impl NotRead {
    /// For the user; `project`: the text as JSON, which names the objects.
    pub fn message(self, project: Option<&Value>) -> String {
        let NotRead { path, error } = self;
        let Some(path) = path else { return tr_fmt!("Not a valid project file: {}", error) };
        let place = project.map_or_else(|| path.clone(), |project| place(project, &path));
        let missing = project.is_some_and(|project| steps(&path).iter().try_fold(project, |v, step| step.of(v)).is_some_and(holds_odd));
        if missing {
            return tr_fmt!("Not a valid project file: {}. A copy without the missing number can be saved (Rescue copy, rescue_project)", format!("{place}: {error}"));
        }
        tr_fmt!("Not a valid project file: {}", format!("{place}: {error}"))
    }
}

/// A place of a project file for the user: its path, and the objects on the way to it by their names.
pub fn place(project: &Value, path: &str) -> String {
    let (mut at, mut names) = (Some(project), Vec::new());
    for step in steps(path) {
        at = at.and_then(|v| step.of(v));
        if let (Step::Index(_), Some(name)) = (&step, at.and_then(|v| name_of(project, v))) {
            names.push(name);
        }
    }
    if names.is_empty() { path.to_string() } else { format!("{path} ({})", names.join(", ")) }
}

fn name_of(project: &Value, object: &Value) -> Option<String> {
    // A file names a device by the id of its row in `names`.
    let named = |v: &Value| {
        let id = v.get("id")?;
        project.get("names")?.as_array()?.iter().find(|row| row.get("id") == Some(id))?.get("name")?.as_str().map(str::to_string)
    };
    let text = |v: &Value| v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string())).or_else(|| named(v));
    ["tag", "number", "name", "title", "id"].iter().find_map(|key| object.get(key).and_then(text).filter(|t| !t.trim().is_empty()))
}

enum Step {
    Field(String),
    Index(usize),
}

impl Step {
    fn of<'a>(&self, v: &'a Value) -> Option<&'a Value> {
        match self {
            Step::Index(i) => v.get(*i),
            Step::Field(name) => v.get(name.as_str()),
        }
    }
}

/// The steps of a path (`pages[1].symbols[0].pos.x`); a key of a map with a dot in it becomes several, which name nothing.
fn steps(path: &str) -> Vec<Step> {
    let mut out = Vec::new();
    for part in path.split('.') {
        let (name, mut rest) = part.split_once('[').map_or((part, ""), |(name, rest)| (name, rest));
        if !name.is_empty() {
            out.push(Step::Field(name.to_string()));
        }
        while let Some((index, after)) = rest.split_once(']') {
            match index.parse() {
                Ok(index) => out.push(Step::Index(index)),
                Err(_) => break,
            }
            rest = after.strip_prefix('[').unwrap_or_default();
        }
    }
    out
}

/// A number a project file lacks, as it can be found again in the files the project is split into.
pub struct Place {
    /// The innermost object on the way that has a name or id: the key and its value.
    object: Option<(&'static str, Value)>,
    /// The steps from there.
    way: Vec<Step>,
}

impl Place {
    /// The place where reading the project `text` stops for want of a number, if that is why.
    pub fn not_read(text: &str) -> Option<Place> {
        let path = Project::parse_told(text).err()?.path?;
        let project: Value = serde_json::from_str(text).ok()?;
        let (mut at, mut object, mut way) = (&project, None, Vec::new());
        for step in steps(&path) {
            at = step.of(at)?;
            way.push(step);
            if let Some(key) = ["id", "number", "tag", "name"].into_iter().find(|key| at.get(key).is_some_and(|v| v.is_string() || v.is_u64())) {
                (object, way) = (Some((key, at[key].clone())), Vec::new());
            }
        }
        holds_odd(at).then_some(Place { object, way })
    }

    /// Whether the file `content` holds the object with the number missing.
    pub fn is_in(&self, content: &[u8]) -> bool {
        let Ok(file) = serde_json::from_slice::<Value>(content) else { return false };
        // A file holds a field of the project without its name.
        (0..=self.way.len().min(1)).any(|from| self.found(&file, &self.way[from..]))
    }

    fn found(&self, v: &Value, way: &[Step]) -> bool {
        let here = self.object.as_ref().is_none_or(|(key, value)| v.get(key) == Some(value));
        if here && way.iter().try_fold(v, |v, step| step.of(v)).is_some_and(holds_odd) {
            return true;
        }
        match v {
            Value::Array(list) => list.iter().any(|v| self.found(v, way)),
            Value::Object(map) => map.values().any(|v| self.found(v, way)),
            _ => false,
        }
    }
}

/// Whether `v` is no number or holds one that is none (a value read as a whole tells no place inside it).
fn holds_odd(v: &Value) -> bool {
    match v {
        Value::Array(list) => list.iter().any(holds_odd),
        Value::Object(map) => map.values().any(holds_odd),
        _ => odd(v),
    }
}

/// Whether the JSON value is no number an `f32` holds: `null`, or one too large.
fn odd(v: &Value) -> bool {
    v.is_null() || v.as_f64().is_some_and(|n| !(n as f32).is_finite())
}

/// Optional numbers whose absence means "no limit": a check passes without them. No program writes `null` for "no limit",
/// it leaves the field out; versions before wrote it for a number that is not finite.
pub(super) const LIMITS: [&str; 19] = [
    "voltage_drop", "disconnect_final", "disconnect_distribution", "min_cross_section_power", "min_cross_section_control", "load_reserve", "max_unbalance",
    "direct_metering_max", "main_breaker_default", "main_breaker_max", "rfz_height", "meter_wiring",
    "min_room", "min", "max",
    // The clearances of an item given by hand.
    "above", "below", "left", "right",
];

pub(super) fn is_limit(path: &str) -> bool {
    LIMITS.contains(&path.rsplit('.').next().unwrap_or_default())
}

/// The places where the file `project` holds `null` and `read`, the project read from it, holds nothing: an optional value
/// that was lost. A `null` in data kept as it is (that of other programs) is none.
pub(super) fn unset(project: &Value, read: &Project) -> Vec<String> {
    fn nulls(v: &Value, back: Option<&Value>, path: &str, found: &mut Vec<String>) {
        match v {
            Value::Null if back.is_none_or(|back| !back.is_null()) => found.push(path.to_string()),
            Value::Array(list) => list.iter().enumerate().for_each(|(i, v)| nulls(v, back.and_then(|back| back.get(i)), &format!("{path}[{i}]"), found)),
            Value::Object(map) => map.iter().for_each(|(key, v)| nulls(v, back.and_then(|back| back.get(key)), &if path.is_empty() { key.clone() } else { format!("{path}.{key}") }, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    let back = read.json().ok().and_then(|text| serde_json::from_str::<Value>(&text).ok());
    nulls(project, back.as_ref(), "", &mut found);
    found
}

/// Sets the fields of [`UNKNOWN_AS_ZERO`] a file holds no number for to 0. Returns their places, for the user.
pub(super) fn set_unknown(project: &mut Value) -> Vec<String> {
    fn go(v: &mut Value, way: &[&str], path: String, found: &mut Vec<String>) {
        let Some((step, rest)) = way.split_first() else {
            if odd(v) {
                *v = Value::from(0);
                found.push(path);
            }
            return;
        };
        match v {
            Value::Array(list) if *step == "*" => list.iter_mut().enumerate().for_each(|(i, v)| go(v, rest, format!("{path}[{i}]"), found)),
            Value::Object(map) if *step == "*" => map.iter_mut().for_each(|(key, v)| go(v, rest, format!("{path}.{key}"), found)),
            Value::Object(map) => {
                if let Some(v) = map.get_mut(*step) {
                    go(v, rest, if path.is_empty() { step.to_string() } else { format!("{path}.{step}") }, found);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    UNKNOWN_AS_ZERO.iter().for_each(|way| go(project, way, String::new(), &mut found));
    found.iter().map(|path| place(project, path)).collect()
}

/// Whether the JSON `text` may hold a number no `f32` does (`1e39`): only then the project read from it is looked through.
/// A digit, an exponent of two digits from 38 or of three, or 39 digits in a row; a text with them is looked through too.
/// Every file is opened over this: a block of text without an `e` after a digit is passed at once.
pub(super) fn may_be_too_large(text: &str) -> bool {
    const BLOCK: usize = 64;
    /// A run of 39 digits has one at a multiple of it.
    const STRIDE: usize = 32;
    let bytes = text.as_bytes();
    let digits = |from: &mut dyn Iterator<Item = &u8>| from.take_while(|b| b.is_ascii_digit()).count();
    let long = |i: usize| bytes[i].is_ascii_digit() && digits(&mut bytes[..i].iter().rev()) + digits(&mut bytes[i..].iter()) > 38;
    let exponent = |i: usize| {
        let rest = &bytes[i + 1..];
        let rest = rest.strip_prefix(b"+").unwrap_or(rest);
        let zeros = rest.iter().take_while(|b| **b == b'0').count();
        match digits(&mut rest[zeros..].iter()) {
            0 | 1 => false,
            2 => rest[zeros] > b'3' || rest[zeros] == b'3' && rest[zeros + 1] >= b'7',
            _ => true,
        }
    };
    let marks = |before: u8, b: u8| (b | 0x20 == b'e') & before.is_ascii_digit();
    (0..bytes.len()).step_by(STRIDE).any(long)
        || (1..bytes.len()).step_by(BLOCK).any(|at| {
            let here = &bytes[at..(at + BLOCK).min(bytes.len())];
            let before = &bytes[at - 1..at - 1 + here.len()];
            before.iter().zip(here).fold(false, |found, (a, b)| found | marks(*a, *b)) && (0..here.len()).any(|k| marks(before[k], here[k]) && exponent(at + k))
        })
}

pub mod copy;
pub mod unknown;

#[cfg(test)]
mod tests;
