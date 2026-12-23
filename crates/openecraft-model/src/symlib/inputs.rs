//! Inputs of symbols and the conditions of their elements (roadmap 2.48, ADR 0017).
//!
//! A symbol declares the parameters it reads ([`SymbolInput`]). Its connection points
//! ([`UserPin::when`]) and graphics ([`Prim::When`]) can carry a condition over them in the
//! format language: `usb`, `outlets >= 2`. A placed symbol carries its values in its key, as it
//! does its scale: `user:socket?outlets=3&usb=true@0.5` ([`with_values`], [`values_of`]).
//! [`resolve`] gives the plain symbol a combination of values draws, which is what everything
//! but the symbol editor sees ([`super::Symbols::get`]); a key without values draws with the
//! defaults. The shipped symbols take values as the user symbols of a project do
//! (`inst_socket_outlet?outlets=3`).
//!
//! A condition that cannot be decided (an input without a value, an unknown name, an error)
//! shows its element, so that a mistake never takes a connection point with its wire away.

use super::{scale_of, scaled_key, UserSymbol};
use crate::symbols::{BlockRow, FieldKind, Prim};
use openecraft_base::format_lang::{self, find_unit, Options, Resolve, ResolveError, Step, Value};
use openecraft_i18n::{tr, tr_fmt};
use std::borrow::Cow;
use std::collections::BTreeMap;
pub use crate::model::symlib::{InputKind, SymbolInput};

/// Separates the values of a placed symbol from its key.
const VALUES_MARK: char = '?';

/// The values of a placed symbol by the name of their input, as texts (`true`, `3`, `16 A`).
pub type Values = BTreeMap<String, String>;

/// The key of the library symbol a placed key names, without its values and its scale.
pub fn library_key(key: &str) -> &str {
    let base = scale_of(key).0;
    split(base).map_or(base, |(key, _)| key)
}

/// The key and the text of the values of a key without scale; none for a key without values.
fn split(key: &str) -> Option<(&str, &str)> {
    let (base, text) = key.split_once(VALUES_MARK)?;
    let pair = |p: &str| p.split_once('=').is_some_and(|(name, _)| valid_name(name));
    (text.split('&').all(pair)).then_some((base, text))
}

/// The values a placed key carries.
pub fn values_of(key: &str) -> Values {
    let Some((_, text)) = split(scale_of(key).0) else { return Values::new() };
    text.split('&').filter_map(|p| p.split_once('=')).map(|(name, value)| (name.to_string(), unescape(value))).collect()
}

/// `key` with the values `values` in place of its own, at its scale.
pub fn with_values(key: &str, values: &Values) -> String {
    let base = library_key(key);
    if values.is_empty() {
        return rescaled(base.to_string(), key);
    }
    let text: Vec<String> = values.iter().map(|(name, value)| format!("{name}={}", escape(value))).collect();
    rescaled(format!("{base}{VALUES_MARK}{}", text.join("&")), key)
}

/// The library symbol `library` placed as `key` is: with its values and its scale.
pub fn placed_as(library: &str, key: &str) -> String {
    with_values(&rescaled(library_key(library).to_string(), key), &values_of(key))
}

/// `key` with the values of the placed key `from` that the inputs of its symbol take; `key` as
/// it is when it has values of its own.
pub fn taken_over(prj: &crate::model::Project, key: &str, from: &str) -> String {
    let (own, had) = (values_of(key), values_of(from));
    let Some(u) = super::library_symbol(prj, key).filter(|_| own.is_empty() && !had.is_empty()) else { return key.to_string() };
    let values = u.inputs.iter().filter_map(|i| Some((i.name.clone(), i.check(had.get(&i.name)?).ok()?))).collect();
    with_values(key, &values)
}

/// `base` at the scale of `key`.
fn rescaled(base: String, key: &str) -> String {
    match scale_of(key).1 {
        1.0 => base,
        factor => scaled_key(&base, factor),
    }
}

fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if c.is_whitespace() || c.is_control() || "%&=?@".contains(c) {
            let mut bytes = [0; 4];
            c.encode_utf8(&mut bytes).bytes().for_each(|b| out.push_str(&format!("%{b:02X}")));
        } else {
            out.push(c);
        }
    }
    out
}

fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        let code = (bytes[i] == b'%').then(|| bytes.get(i + 1..i + 3)).flatten().and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(code.unwrap_or(bytes[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether `name` can name an input: a word a condition reads as a name.
pub fn valid_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') && !format_lang::KEYWORDS.contains(&name)
}

impl SymbolInput {
    /// `text` as the input keeps it (`3.0` is `3`), or why it does not take it.
    pub fn check(&self, text: &str) -> Result<String, String> {
        let text = text.trim();
        let kept = match self.kind {
            InputKind::Bool if !matches!(text, "true" | "false") => return Err(tr_fmt!("{} takes true or false", self.name)),
            InputKind::Number => match number(text) {
                Some(value) => value.text(),
                None => return Err(tr_fmt!("{} takes a number", self.name)),
            },
            InputKind::Bool | InputKind::Text => text.to_string(),
        };
        let takes = |v: &String| match self.kind {
            InputKind::Number => number(v).is_some_and(|v| v.text() == kept),
            _ => v.trim() == kept,
        };
        if self.values.is_empty() || self.values.iter().any(takes) {
            Ok(kept)
        } else {
            Err(tr_fmt!("{} takes one of: {}", self.name, self.values.join(", ")))
        }
    }

    /// The value a condition reads for `text`.
    fn value(&self, text: &str) -> Result<Value, String> {
        let text = self.check(text)?;
        Ok(match self.kind {
            InputKind::Bool => Value::Bool(text == "true"),
            InputKind::Number => number(&text).unwrap_or(Value::Empty),
            InputKind::Text => Value::Text(text),
        })
    }
}

/// A number, or one with a unit (`16 A`).
fn number(text: &str) -> Option<Value> {
    let text = text.trim();
    if let v @ Value::Num(_) = Value::parse(text) {
        return Some(v);
    }
    let at = text.find(|c: char| !(c.is_ascii_digit() || "+-.".contains(c)))?;
    match Value::parse(&text[..at]) {
        Value::Num(x) => find_unit(text[at..].trim()).map(|unit| Value::quantity(x, unit)),
        _ => None,
    }
}

/// The inputs of a symbol with the values of one placement, asked by its conditions.
struct Scope<'a> {
    inputs: &'a [SymbolInput],
    values: &'a Values,
}

impl Resolve for Scope<'_> {
    fn path(&mut self, steps: &[Step]) -> Result<Value, ResolveError> {
        let [Step { name, index: None, .. }] = steps else { return Err(ResolveError::Unknown) };
        let input = self.inputs.iter().find(|i| i.name == *name).ok_or(ResolveError::Unknown)?;
        match self.values.get(name).or(input.default.as_ref()) {
            Some(text) => input.value(text).map_err(ResolveError::Message),
            None => Err(ResolveError::Message(tr_fmt!("The input {} has no value", name))),
        }
    }
}

/// Whether the condition `when` holds for `values`, or why it cannot be decided.
pub fn holds(inputs: &[SymbolInput], when: &str, values: &Values) -> Result<bool, String> {
    let expr = format_lang::parse(when).map_err(|e| e.to_string())?;
    match format_lang::evaluate(&expr, &mut Scope { inputs, values }, &Options::default()).value {
        Value::Error(e) => Err(e),
        value => Ok(value.truth()),
    }
}

/// What is wrong with the condition `when` whatever the values: it does not parse, or it reads a
/// name that is no input.
pub fn condition_problem(inputs: &[SymbolInput], when: &str) -> Option<String> {
    let expr = match format_lang::parse(when) {
        Ok(expr) => expr,
        Err(e) => return Some(e.to_string()),
    };
    format_lang::names(&expr).into_iter().find(|n| !inputs.iter().any(|i| i.name == *n)).map(|n| tr_fmt!("{} is no input of the symbol", n))
}

/// Problems of the inputs and conditions of `u` ([`super::problems`]).
pub fn problems(u: &UserSymbol) -> Vec<String> {
    let mut out = Vec::new();
    for (i, input) in u.inputs.iter().enumerate() {
        if !valid_name(&input.name) {
            out.push(tr_fmt!("{} is no name of an input: lowercase letters, digits and _, not a word of the format language", input.name));
        }
        if u.inputs[..i].iter().any(|o| o.name == input.name) {
            out.push(tr_fmt!("The input {} is there twice", input.name));
        }
        if input.kind == InputKind::Number && input.values.iter().any(|v| number(v).is_none()) {
            out.push(tr_fmt!("{} takes a number", input.name));
        }
        out.extend(input.default.as_ref().and_then(|d| input.check(d).err()));
    }
    for when in conditions(u) {
        out.extend(condition_problem(&u.inputs, when).map(|e| tr_fmt!("Condition {}: {}", when, e)));
    }
    out
}

/// The conditions of `u`, each once.
pub fn conditions(u: &UserSymbol) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    let mut add = |when| {
        if !out.contains(&when) {
            out.push(when);
        }
    };
    u.pins.iter().filter(|pin| !pin.when.is_empty()).for_each(|pin| add(&pin.when));
    for mut prim in &u.prims {
        while let Prim::When { when, draw } = prim {
            add(when);
            prim = draw;
        }
    }
    out
}

/// Whether what `u` draws can depend on values.
pub fn is_conditional(u: &UserSymbol) -> bool {
    u.pins.iter().any(|pin| !pin.when.is_empty()) || u.prims.iter().any(|prim| matches!(prim, Prim::When { .. }))
}

/// Which connection points and which graphics of `u` are there with `values`.
pub fn shown(u: &UserSymbol, values: &Values) -> (Vec<bool>, Vec<bool>) {
    // Elements often share a condition: each is decided once.
    let mut decided: BTreeMap<&str, bool> = BTreeMap::new();
    let mut holds = |when| *decided.entry(when).or_insert_with(|| holds(&u.inputs, when, values).unwrap_or(true));
    let pins = u.pins.iter().map(|pin| pin.when.is_empty() || holds(&pin.when)).collect();
    let prims = u.prims.iter().map(|mut prim| {
        let mut there = true;
        while let Prim::When { when, draw } = prim {
            there &= holds(when);
            prim = draw;
        }
        there
    });
    let prims = prims.collect();
    (pins, prims)
}

/// The symbol `u` draws with `values`: the elements whose condition holds, without conditions,
/// and the connection points it has, as their places in `u`.
pub fn resolve<'a>(u: &'a UserSymbol, values: &Values) -> (Cow<'a, UserSymbol>, Vec<usize>) {
    if !is_conditional(u) {
        return (Cow::Borrowed(u), (0..u.pins.len()).collect());
    }
    let (pins, prims) = shown(u, values);
    let pins: Vec<usize> = (0..u.pins.len()).filter(|&i| pins[i]).collect();
    let mut places = vec![None; u.pins.len()];
    pins.iter().enumerate().for_each(|(new, &old)| places[old] = Some(new));
    let at = |old: usize| places.get(old).copied().flatten();
    let prims = u.prims.iter().zip(prims).filter(|(_, there)| *there).filter_map(|(prim, _)| moved_fields(prim.plain(), &at)).collect();
    let keyed = |i: &usize| at(*i);
    let out = UserSymbol {
        key: u.key.clone(),
        prims,
        pins: pins.iter().map(|&i| crate::model::symlib::UserPin { when: String::new(), ..u.pins[i].clone() }).collect(),
        fluid_ports: u.fluid_ports.iter().filter_map(|(i, v)| Some((keyed(i)?, *v))).collect(),
        pin_directions: u.pin_directions.iter().filter_map(|(i, v)| Some((keyed(i)?, *v))).collect(),
        pin_label_sides: u.pin_label_sides.iter().filter_map(|(i, v)| Some((keyed(i)?, *v))).collect(),
        bridges: u.bridges.iter().filter_map(|&(a, b)| Some((at(a)?, at(b)?))).collect(),
        plc_channels: u
            .plc_channels
            .iter()
            .map(|c| crate::symbols::PlcChannelDef { pins: c.pins.iter().filter_map(keyed).collect(), signal_pin: c.signal_pin.and_then(at), ..c.clone() })
            .collect(),
        ..u.clone()
    };
    (Cow::Owned(out), pins)
}

/// The graphic with the connection point fields it shows at their new places; none for the field
/// of a connection point the symbol does not have.
pub fn moved_fields(prim: &Prim, at: &impl Fn(usize) -> Option<usize>) -> Option<Prim> {
    if let Prim::When { when, draw } = prim {
        return Some(Prim::When { when: when.clone(), draw: Box::new(moved_fields(draw, at)?) });
    }
    let field = |kind: FieldKind| match kind {
        FieldKind::Pin(i) => at(i).map(FieldKind::Pin),
        kind => Some(kind),
    };
    let mut out = prim.clone();
    match &mut out {
        Prim::Field { kind, .. } => *kind = field(*kind)?,
        Prim::PropertyBlock(block) => block.rows.retain_mut(|row| match row {
            BlockRow::Field(kind) => field(*kind).is_some_and(|new| {
                *kind = new;
                true
            }),
            _ => true,
        }),
        _ => {}
    }
    Some(out)
}

/// The values `values` of a placement of a symbol with `inputs`, checked: each as its input keeps
/// it, refused for a name that is no input.
pub fn checked(inputs: &[SymbolInput], values: &Values) -> Result<Values, String> {
    if inputs.is_empty() && !values.is_empty() {
        return Err(tr("The symbol has no inputs").to_string());
    }
    let input = |name: &String| inputs.iter().find(|i| i.name == *name).ok_or_else(|| tr_fmt!("{} is no input of the symbol", name));
    values.iter().map(|(name, value)| Ok((name.clone(), input(name)?.check(value)?))).collect()
}

#[cfg(test)]
mod tests;
