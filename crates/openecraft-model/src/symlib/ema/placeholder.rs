//! PXF placeholder control data. Placed objects already contain the selected
//! value set. Preserve alternate assignments separately from schematic pins.
use super::*;

#[derive(Debug, Serialize, Deserialize)]
pub struct Placeholder {
    pub object: String,
    pub name: String,
    pub selected: String,
    pub variables: Vec<String>,
    pub sets: Vec<Set>,
    pub bindings: Vec<Binding>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Set {
    pub name: String,
    pub values: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Binding {
    pub object: String,
    pub property: String,
    pub index: String,
    pub expression: String,
    /// The tag of the device whose symbol draws the function `object` (empty: it has none, the variant is one symbol);
    /// none for any other object. Known only where the file is read.
    #[serde(skip)]
    pub device: Option<String>,
}

/// An object of the file, a property of it and its index (`0`: it has none).
pub type Place = (String, String, String);

/// The text of a free text, as placeholder objects assign it.
const TEXT: &str = "511";

/// The place of the text the graphic `el` shows.
pub(super) fn text_of(el: &Element) -> Place {
    (el.attribute("A1").unwrap_or("").into(), TEXT.into(), "0".into())
}

impl Binding {
    pub fn place(&self) -> Place {
        (self.object.clone(), self.property.clone(), if self.index.is_empty() { "0".into() } else { self.index.clone() })
    }

    /// The property of a function here that is the one assigned: a key of the property list, or `part`.
    pub fn key(&self) -> Option<&'static str> {
        Some(match (self.property.as_str(), self.index.as_str()) {
            ("20011", "" | "0") => "function.function_text",
            ("20024", "" | "0") => "function.mounting_site",
            ("20027", "" | "0") => "function.technical",
            // The part numbers after the first are those of accessories.
            ("20100", "" | "0" | "1") => "part",
            _ => return None,
        })
    }
}

/// A piece of the text an assignment writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    /// A variable by its place in the list.
    Variable(usize),
}

impl Placeholder {
    /// What `expression` writes: variables stand in angle brackets, also with the width of a line (`<Name[20,1]>`),
    /// and a doubled bracket is one. An expression that is the name of a variable is that variable.
    pub fn pieces(&self, expression: &str) -> Vec<Piece> {
        let variable = |name: &str| self.variables.iter().position(|v| v.trim() == name.trim() && !name.trim().is_empty());
        if let Some(i) = variable(expression) {
            return vec![Piece::Variable(i)];
        }
        let (mut out, mut text, mut rest) = (Vec::new(), String::new(), expression);
        while let Some(c) = rest.chars().next() {
            let after = &rest[c.len_utf8()..];
            if matches!(c, '<' | '>') && after.starts_with(c) {
                text.push(c);
                rest = &after[1..];
                continue;
            }
            let named = (c == '<').then(|| after.split_once('>')).flatten();
            let known = named.and_then(|(name, after)| Some((variable(name).or_else(|| variable(name.strip_suffix(']')?.rsplit_once('[')?.0))?, after)));
            if let Some((i, after)) = known {
                if !text.is_empty() {
                    out.push(Piece::Text(std::mem::take(&mut text)));
                }
                out.push(Piece::Variable(i));
                rest = after;
            } else {
                text.push(c);
                rest = after;
            }
        }
        if !text.is_empty() {
            out.push(Piece::Text(text));
        }
        out
    }

    /// Its assignments that depend on the value set, with what they write.
    pub fn assignments(&self) -> impl Iterator<Item = (&Binding, Vec<Piece>)> {
        self.bindings.iter().map(|b| (b, self.pieces(&b.expression))).filter(|(_, pieces)| pieces.iter().any(|p| matches!(p, Piece::Variable(_))))
    }
}

impl Variant {
    /// Whether the assignment of a placeholder object of the variant writes something here.
    pub fn takes(&self, b: &Binding) -> bool {
        (b.device.is_some() && b.key().is_some()) || self.bound_texts.iter().any(|t| t.place == b.place())
    }
}

/// Finds the devices of the functions the placeholder objects assign, and warns of the assignments nothing here takes.
/// `split`: the devices of the variant are symbols of their own.
pub(super) fn link(v: &mut Variant, functions: &[&Element], split: bool) {
    let tag = |object: &str| {
        let tag = device_tag(functions.iter().find(|el| el.attribute("A1") == Some(object))?);
        (tag.is_some() || !split).then(|| tag.unwrap_or("").to_string())
    };
    if !split {
        v.sole_device = functions.iter().find_map(|el| device_tag(el)).unwrap_or("").into();
    }
    for b in v.placeholders.iter_mut().flat_map(|p| &mut p.bindings) {
        b.device = tag(&b.object);
    }
    let left = v.placeholders.iter().flat_map(Placeholder::assignments).filter(|(b, _)| !v.takes(b));
    let left: Vec<String> = left.map(|(b, _)| format!("placeholder assignment of property {} of {} has no counterpart", b.property, b.object)).collect();
    v.warnings.extend(left);
}

fn list(raw: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut iter = raw.chars().peekable();
    while let Some(c) = iter.next() {
        match c {
            ';' => fields.push(String::new()),
            '\\' if matches!(iter.peek(), Some(';' | '\\')) => fields.last_mut().unwrap().push(iter.next().unwrap()),
            _ => fields.last_mut().unwrap().push(c),
        }
    }
    fields
}

pub(super) fn read(el: &Element) -> Placeholder {
    Placeholder {
        object: el.attribute("A1").unwrap_or("").into(),
        name: el.attribute("A1892").unwrap_or("").into(),
        selected: el.child("P11").and_then(|p| p.attribute("P19301")).unwrap_or("").into(),
        variables: el.attribute("A1896").map(list).unwrap_or_default(),
        sets: el
            .all("S114x1894")
            .map(|s| Set { name: s.attribute("A2011").unwrap_or("").into(), values: s.attribute("A2012").map(list).unwrap_or_default() })
            .collect(),
        bindings: el
            .all("S109x1895")
            .flat_map(|s| {
                s.all("S115x1904").map(move |b| Binding {
                    object: s.attribute("R1906").unwrap_or("").into(),
                    property: b.attribute("A1911").unwrap_or("").into(),
                    index: b.attribute("A1912").unwrap_or("").into(),
                    expression: b.attribute("A1913").unwrap_or("").into(),
                    device: None,
                })
            })
            .collect(),
    }
}
