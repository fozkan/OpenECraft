//! The macros of an EPLAN macro file (roadmap 2.49): the variants of one representation type are the variants of one
//! macro, and the placeholder objects of its drawings its parameters. Each has a parameter for the choice of its value
//! set and one for every variable; its value sets are the combinations, its assignments the bindings.

use super::{eplan_window, native_items, window, Macro, MacroVariant, ValueSet};
use crate::macro_class::MacroClassExt;
use crate::model::macro_class::{Binding, Child, ChildKind, Children, Combination, Parameter, ParameterKind, Values};
use crate::model::VAnchor;
use crate::ops::Clip;
use crate::symbols::{FieldKind, Func, Prim};
use crate::symlib::ema::placeholder::{Piece, Placeholder};
use crate::symlib::ema::{self, Variant};
use crate::symlib::{inputs, translate};
use std::collections::{BTreeMap, BTreeSet};

/// The most combinations a macro gets: every value set of a placeholder object goes with every one of the others.
const MAX_COMBINATIONS: usize = 500;

/// The macros of the variants of a file: one for each representation type with several drawings or with value sets,
/// else the window macro of its variant ([`eplan_window`]). A PLC channel on its own is placed as a symbol, which
/// finds its card, and is in none.
pub fn eplan_macros(variants: &[Variant]) -> Vec<Macro> {
    let mut types: Vec<u32> = Vec::new();
    for v in variants {
        if !types.contains(&v.function_type) {
            types.push(v.function_type);
        }
    }
    types.into_iter().filter_map(|function_type| {
        let mut drawn: Vec<&Variant> = variants.iter().filter(|v| v.function_type == function_type && draws(v)).collect();
        drawn.sort_by_key(|v| v.variant_id);
        let m = joined(&drawn)?;
        if m.variants.is_empty() && !m.is_class() { eplan_window(drawn[0]) } else { Some(m) }
    }).collect()
}

/// Whether the variant is a drawing of a macro.
fn draws(v: &Variant) -> bool {
    let channel = v.symbol.plc_channel.is_some() || !v.symbol.plc_channels.is_empty();
    let symbol = |s: &crate::symlib::UserSymbol| !s.prims.is_empty() || !s.pins.is_empty();
    !v.devices.is_empty() || !v.connections.is_empty() || (symbol(&v.symbol) && !channel)
}

/// EPLAN's letter of a variant: A to Z, and numbered after that.
fn letter(id: u32) -> String {
    let letter = char::from(b'A' + (id % 26) as u8);
    if id < 26 { letter.to_string() } else { format!("{letter}{}", id / 26) }
}

/// A placeholder object with the names of its parameters.
struct Choice<'a> {
    of: &'a Placeholder,
    /// The parameter for its value set.
    set: String,
    /// Those of its variables.
    variables: Vec<String>,
    /// The names of its value sets.
    names: Vec<String>,
}

/// Whether two placeholder objects have the same table of values.
fn same(a: &Placeholder, b: &Placeholder) -> bool {
    a.name == b.name && a.variables == b.variables && a.sets.len() == b.sets.len() && a.sets.iter().zip(&b.sets).all(|(a, b)| a.name == b.name && a.values == b.values)
}

/// `text` as a name that is none of `taken`.
fn free_name(text: &str, fallback: &str, taken: &mut BTreeSet<String>) -> String {
    let mut name = String::new();
    for c in text.trim().to_lowercase().chars() {
        match c {
            'ä' => name.push_str("ae"),
            'ö' => name.push_str("oe"),
            'ü' => name.push_str("ue"),
            'ß' => name.push_str("ss"),
            _ if c.is_ascii_alphanumeric() => name.push(c),
            _ if !name.ends_with('_') => name.push('_'),
            _ => {}
        }
    }
    let mut name = name.trim_matches('_').to_string();
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert_str(0, "v_");
    }
    if name.is_empty() {
        name = fallback.into();
    }
    let usable = |n: &String| inputs::valid_name(n) && ![crate::macro_class::PART, crate::macro_class::VARIANT].contains(&n.as_str()) && !taken.contains(n);
    let name = std::iter::once(name.clone()).chain((2..).map(|i| format!("{name}_{i}"))).find(usable).unwrap_or(name);
    taken.insert(name.clone());
    name
}

/// The choices of the drawings: placeholder objects with value sets that write something, as many as
/// [`MAX_COMBINATIONS`] allows; and for each drawing the choice of every one of its placeholder objects.
///
/// Objects of one name and table are one choice, as EPLAN shows them, unless they were saved with different value
/// sets. Those without a name are chosen apart. The first of a drawing is the first of the others as well.
fn choices<'a>(drawn: &[&'a Variant]) -> (Vec<Choice<'a>>, Vec<Vec<Option<usize>>>) {
    let mut found: Vec<&Placeholder> = Vec::new();
    let mut rows = 1;
    let mut of_drawings = Vec::new();
    for v in drawn {
        let mut own: Vec<Option<usize>> = Vec::new();
        for p in &v.placeholders {
            if p.sets.is_empty() || !p.assignments().any(|(b, _)| v.takes(b)) {
                own.push(None);
                continue;
            }
            let alike = |i: &usize| same(p, found[*i]);
            let shared = own.iter().flatten().copied().find(|i| alike(i) && !p.name.trim().is_empty() && p.selected == found[*i].selected);
            let mut choice = shared.or_else(|| (0..found.len()).find(|i| alike(i) && !own.contains(&Some(*i))));
            if choice.is_none() && rows * p.sets.len() <= MAX_COMBINATIONS {
                rows *= p.sets.len();
                found.push(p);
                choice = Some(found.len() - 1);
            }
            own.push(choice);
        }
        of_drawings.push(own);
    }
    let mut taken = BTreeSet::new();
    let mut out: Vec<Choice> = found.into_iter().map(|of| {
        let mut names: Vec<String> = Vec::new();
        for (i, set) in of.sets.iter().enumerate() {
            let name = if set.name.trim().is_empty() { (i + 1).to_string() } else { set.name.trim().to_string() };
            let name = std::iter::once(name.clone()).chain((2..).map(|n| format!("{name} ({n})"))).find(|n| !names.contains(n)).unwrap_or(name);
            names.push(name);
        }
        Choice { of, set: free_name(&of.name, "value_set", &mut taken), variables: Vec::new(), names }
    }).collect();
    for c in &mut out {
        c.variables = c.of.variables.iter().map(|v| free_name(v, "value", &mut taken)).collect();
    }
    (out, of_drawings)
}

/// The expression that gives the text `pieces`.
fn expression(pieces: &[Piece], variables: &[String]) -> String {
    let piece = |p: &Piece| match p {
        Piece::Variable(i) => variables[*i].clone(),
        Piece::Text(text) => quoted(text),
    };
    pieces.iter().map(piece).collect::<Vec<_>>().join(" & ")
}

/// `text` as a literal of the format language.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\t', "\\t"))
}

/// A drawing of the macro and what its placeholder objects write: the child, the property and the expression.
#[derive(Default)]
struct Drawing {
    clip: Clip,
    children: Children,
    writes: Vec<(Child, &'static str, String)>,
    /// The choices that write something, by place.
    used: BTreeSet<usize>,
}

/// The drawing of the variant, whose placeholder objects have the choices `own`. A symbol gets the function text a value set gives it in place of the text drawn, and
/// every other drawn text that follows from one becomes a text of its own.
fn drawing(v: &Variant, choices: &[Choice], own: &[Option<usize>]) -> Drawing {
    let mut d = Drawing { clip: window(v).clip, ..Default::default() };
    // A variant of one symbol is a device as well.
    if let Some(s) = d.clip.symbols.first_mut().filter(|_| v.devices.is_empty() && v.connections.is_empty()).filter(|s| s.sym == v.symbol.key) {
        if !v.sole_device.is_empty() {
            s.set_tag(v.sole_device.clone());
        } else if matches!(v.symbol.func, Func::Main { .. }) {
            s.set_tag(format!("-{}1", if v.symbol.letter.is_empty() { "A" } else { &v.symbol.letter }));
        }
    }
    let mut changed = BTreeSet::new();
    for (p, at) in v.placeholders.iter().zip(own) {
        let Some(at) = *at else { continue };
        for (b, pieces) in p.assignments() {
            let value = expression(&pieces, &choices[at].variables);
            let symbol = b.device.as_ref().and_then(|tag| d.clip.symbols.iter().position(|s| if v.devices.is_empty() { s.sym == v.symbol.key } else { s.tag == *tag }));
            let mut in_symbol = None;
            if let (Some(i), Some(key)) = (symbol, b.key()) {
                let s = &d.clip.symbols[i];
                let child = Child { kind: ChildKind::Symbol, item: s.id };
                // The functions of a device are one symbol: the first that has the property gives it.
                let there = d.writes.iter().find(|w| w.0 == child && w.1 == key).map(|w| w.2 == value);
                if there.is_none() && !(key == crate::macro_class::PART && s.tag.is_empty()) {
                    d.writes.push((child, key, value.clone()));
                }
                if there.unwrap_or(d.writes.iter().any(|w| w.0 == child && w.1 == key)) {
                    d.used.insert(at);
                    in_symbol = (key == "function.function_text").then_some(i);
                }
            }
            for text in v.bound_texts.iter().filter(|t| t.place == b.place()) {
                let found = take(&mut d.clip, &text.prim);
                changed.extend(found);
                let blank = matches!(&text.prim, Prim::Text { text, .. } if text.trim().is_empty());
                if found.is_none() && !blank {
                    continue; // The text is not drawn, or another assignment has it.
                }
                if let Some(i) = in_symbol {
                    show_function_text(&mut d.clip, i, &text.prim);
                    changed.insert(i);
                } else if let Some(item) = own_text(&mut d.clip, &text.prim) {
                    d.used.insert(at);
                    d.writes.push((Child { kind: ChildKind::Text, item }, "text", value.clone()));
                }
            }
        }
    }
    for i in changed {
        ema::restamp(&mut d.clip.symbol_defs[i]);
    }
    // The symbol of the graphics can have been texts only.
    if d.clip.symbol_defs.first().is_some_and(|u| u.prims.is_empty() && u.pins.is_empty()) && d.clip.symbols[0].tag.is_empty() {
        d.clip.symbol_defs.remove(0);
        d.clip.symbols.remove(0);
    }
    for (i, t) in d.clip.texts.iter().enumerate() {
        d.children.insert(format!("text_{}", i + 1), Child { kind: ChildKind::Text, item: t.id });
    }
    d
}

/// Takes the text `prim`, in the coordinates of the variant, out of the symbol that draws it. Returns the place of the
/// symbol; its definition has the same one.
fn take(clip: &mut Clip, prim: &Prim) -> Option<usize> {
    for i in 0..clip.symbol_defs.len() {
        let mut own = prim.clone();
        translate(&mut own, -clip.symbols[i].pos);
        if let Some(at) = clip.symbol_defs[i].prims.iter().position(|p| *p == own) {
            clip.symbol_defs[i].prims.remove(at);
            return Some(i);
        }
    }
    None
}

/// Shows the function text of the symbol `i` where the text `prim` stood.
fn show_function_text(clip: &mut Clip, i: usize, prim: &Prim) {
    if let Prim::Text { pos, size, anchor, angle, .. } = prim {
        let field = Prim::Field { kind: FieldKind::FunctionText, pos: *pos - clip.symbols[i].pos, size: *size, anchor: *anchor, angle: *angle };
        clip.symbol_defs[i].prims.push(field);
    }
}

/// Adds the text `prim` as a text of the page, its first line where a symbol draws it. Returns its ID.
fn own_text(clip: &mut Clip, prim: &Prim) -> Option<u64> {
    let mut text = native_items(&mut vec![prim.clone()]).1.pop()?;
    text.id = clip.texts.len() as u64 + 1;
    let up = crate::draw::baseline(VAnchor::Middle) - crate::draw::baseline(text.valign);
    let (sin, cos) = text.angle.to_radians().sin_cos();
    text.pos = text.pos + crate::geom::p(sin, cos) * (up * text.size);
    clip.texts.push(text);
    clip.texts.last().map(|t| t.id)
}

/// The drawings `drawn` as the variants of one macro; none without a drawing.
fn joined(drawn: &[&Variant]) -> Option<Macro> {
    let first = drawn.first()?;
    let (mut choices, own) = choices(drawn);
    let mut drawings: Vec<Drawing> = drawn.iter().zip(&own).map(|(v, own)| drawing(v, &choices, own)).collect();
    let mut m = window(first);
    let used: BTreeSet<usize> = drawings.iter().flat_map(|d| d.used.iter().copied()).collect();
    let mut at = 0..;
    choices.retain(|_| at.next().is_some_and(|i| used.contains(&i)));
    if drawn.len() > 1 || !choices.is_empty() {
        // Without the variant the name of a drawing has, so that a library with the macro of one drawing gets this one.
        if let Some(name) = m.name.strip_suffix(&format!("/{})", first.variant_id)) {
            m.name = format!("{name})");
        }
    }
    set_choices(&mut m, &choices);
    m.variant = if first.variant_id == 0 { String::new() } else { letter(first.variant_id) };
    let mut parts = drawings.iter_mut().map(|d| (std::mem::take(&mut d.clip), std::mem::take(&mut d.children)));
    (m.clip, m.children) = parts.next()?;
    m.variants = parts
        .zip(&drawn[1..])
        .map(|((clip, children), v)| MacroVariant { name: letter(v.variant_id), description: v.description.clone(), clip, children, ..Default::default() })
        .collect();
    if !choices.is_empty() {
        m.name_children();
        m.bindings = bindings(&m, drawings.into_iter().map(|d| d.writes).collect());
    }
    Some(m)
}

/// The parameters, combinations and presets of the choices.
fn set_choices(m: &mut Macro, choices: &[Choice]) {
    let mut rows = vec![Values::new()];
    for c in choices {
        let selected = c.of.sets.iter().position(|s| s.name == c.of.selected).unwrap_or(0);
        m.parameters.push(Parameter { name: c.set.clone(), kind: ParameterKind::Text, default: Some(c.names[selected].clone()), values: c.names.clone() });
        m.parameters.extend(c.variables.iter().map(|name| Parameter { name: name.clone(), kind: ParameterKind::Text, ..Default::default() }));
        let row = |i: usize| {
            let value = |v: usize| c.of.sets[i].values.get(v).map(|text| ema::display_text(text).trim().to_string()).unwrap_or_default();
            let variables = c.variables.iter().enumerate().map(|(v, name)| (name.clone(), value(v)));
            std::iter::once((c.set.clone(), c.names[i].clone())).chain(variables).collect::<Values>()
        };
        let own: Vec<Values> = (0..c.names.len()).map(row).collect();
        rows = rows.iter().flat_map(|before| own.iter().map(move |own| before.iter().chain(own).map(|(k, v)| (k.clone(), v.clone())).collect())).collect();
        m.value_sets.extend(c.names.iter().map(|name| ValueSet {
            name: if choices.len() == 1 { name.clone() } else { format!("{}: {name}", c.set) },
            values: [(c.set.clone(), name.clone())].into(),
        }));
    }
    if !choices.is_empty() {
        m.combinations = rows.into_iter().map(|values| Combination { values, part: String::new() }).collect();
    }
}

/// The bindings of the macro for what each of its drawings writes. Where one writes something else into a child than
/// another, or nothing, the variant decides.
fn bindings(m: &Macro, writes: Vec<Vec<(Child, &'static str, String)>>) -> Vec<Binding> {
    let children: Vec<&Children> = std::iter::once(&m.children).chain(m.variants.iter().map(|v| &v.children)).collect();
    let names = m.variant_names();
    let mut found: BTreeMap<(&String, &str), BTreeMap<usize, &String>> = BTreeMap::new();
    for (i, writes) in writes.iter().enumerate() {
        for (child, property, value) in writes {
            if let Some((key, _)) = children[i].iter().find(|(_, c)| *c == child) {
                found.entry((key, property)).or_default().insert(i, value);
            }
        }
    }
    let binding = |((key, property), values): ((&String, &str), BTreeMap<usize, &String>)| {
        let nothing = quoted("");
        let mut all = (0..children.len()).filter(|&i| children[i].contains_key(key)).map(|i| (i, values.get(&i).copied().unwrap_or(&nothing)));
        let last = all.next_back().map(|(_, value)| value.clone()).unwrap_or_default();
        let value = all.rev().fold(last, |other, (i, value)| if *value == other { other } else { format!("if({} = {}, {value}, {other})", crate::macro_class::VARIANT, quoted(&names[i])) });
        Binding { child: key.clone(), property: property.into(), value }
    };
    found.into_iter().map(binding).collect()
}

#[cfg(test)]
mod tests;
