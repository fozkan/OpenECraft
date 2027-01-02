//! The components of a macro (roadmap 2.24): a macro contains others, so many of each, with the values its rules
//! give them. [`component_tree`] resolves a macro with its values to the tree of its components, which is never
//! stored; [`problems`] is what is wrong with them whatever the values.

use super::{result, Completed, MacroClassExt, Scope, PART};
use crate::macros::{Macro, MacroKind};
use crate::model::config::{ConfigInstance, Pin};
use crate::model::macro_class::{Component, Parameter, ParameterKind, Values};
use crate::model::structure::Aspect;
use crate::symlib::inputs;
use openecraft_base::format_lang::{self, Value};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeMap;

/// The number of a component in its rules.
pub const INDEX: &str = "index";
/// The most components a tree has.
pub const MOST: usize = 1_000;
/// The longest text a rule of a component gives, in bytes: a small library could otherwise fill the memory.
const LONGEST: usize = 2_000;

/// Finds a macro by its name: in the library, or among those the project keeps.
pub type Find<'f, 'a> = &'f dyn Fn(&str) -> Option<&'a Macro>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    On,
    /// Its `enable` does not hold: nothing below it is resolved.
    Off,
    /// One of its rules or its macro fails, for this reason: nothing below it is resolved.
    Failed(String),
}

/// A component of a resolved tree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Node {
    /// `pump[2]/starter`; the macro itself is the empty path.
    pub path: String,
    pub macro_name: String,
    /// The values its rules give it.
    pub given: Values,
    /// Those with what follows from them; none for a component that is not on.
    pub completed: Completed,
    /// The structure identifiers by aspect, also those of the components around it.
    pub structure: Values,
    /// Whether its macro is a page; one without only groups others.
    pub page: bool,
    pub state: State,
    /// What the configuration decided for it.
    pub pin: Option<Pin>,
}

/// The tree of the components of `root` with `values`, from the top and in the order of the lists. A component that
/// fails is named with its reason, its neighbours are resolved; refused when there are more than [`MOST`].
pub fn component_tree<'a>(find: Find<'_, 'a>, root: &'a Macro, values: &Values) -> Result<Vec<Node>, String> {
    instance_tree(find, root, &ConfigInstance { values: values.clone(), ..Default::default() })
}

/// [`component_tree`] of `root` with the values, structure identifiers and pins of `i`.
pub fn instance_tree<'a>(find: Find<'_, 'a>, root: &'a Macro, i: &ConfigInstance) -> Result<Vec<Node>, String> {
    let mut tree: Vec<Node> = Vec::new();
    // The macros around the component at hand.
    let mut above: Vec<&str> = Vec::new();
    let pin = i.pins.get("").copied();
    let off = pin == Some(Pin::Off);
    let state = if off { State::Off } else { State::On };
    let top = Node { macro_name: root.name.clone(), given: i.values.clone(), structure: i.structure.clone(), pin, state, ..Default::default() };
    let mut open = vec![(0, (!off).then_some(root), top)];
    while let Some((depth, m, mut node)) = open.pop() {
        let Some(m) = m else {
            tree.push(node);
            continue;
        };
        above.truncate(depth);
        let completed = match above.iter().position(|name| *name == m.name) {
            Some(at) => Err(in_itself(above[at..].iter().copied().chain([m.name.as_str()]))),
            None => whole(m).and_then(|()| m.complete(&node.given)),
        };
        match completed {
            Ok(completed) => {
                node.completed = completed;
                node.page = m.kind == MacroKind::Page;
                above.push(&m.name);
                // The macro itself is no component of its own.
                let room = MOST - tree.len() - open.len();
                let below = below(find, m, &node, &i.pins, room).ok_or_else(|| tr_fmt!("The macro {} has more than {} components with these values", root.name, MOST))?;
                open.extend(below.into_iter().rev().map(|(m, node)| (depth + 1, m, node)));
            }
            Err(e) => node.state = State::Failed(e),
        }
        tree.push(node);
    }
    Ok(tree)
}

/// The components of `m`, resolved as `node`, with the macros of those that are on; `None` if there are more than `room`.
fn below<'a>(find: Find<'_, 'a>, m: &Macro, node: &Node, pins: &BTreeMap<String, Pin>, room: usize) -> Option<Vec<(Option<&'a Macro>, Node)>> {
    let parameters = m.parameter_list();
    let mut out = Vec::new();
    for c in &m.components {
        let scope = |index| Scope { parameters: &parameters, values: &node.completed, index };
        let child = |number: Option<usize>| {
            let key = number.map_or_else(|| c.key.clone(), |n| format!("{}[{n}]", c.key));
            let path = if node.path.is_empty() { key } else { format!("{}/{key}", node.path) };
            Node { path, macro_name: c.macro_name.clone(), structure: node.structure.clone(), ..Default::default() }
        };
        let count = match c.count.trim() {
            "" => Ok(None),
            rule => result(rule, &mut scope(None)).and_then(|v| match v {
                Value::Num(n) if n >= 0.0 && n.fract() == 0.0 => Ok(Some(n as usize)),
                v => Err(tr_fmt!("The number of components is not a whole number: {}", v.text())),
            }),
        };
        let numbers: Vec<Option<usize>> = match count {
            Err(e) => {
                out.push((None, Node { state: State::Failed(e), ..child(None) }));
                Vec::new()
            }
            Ok(None) => vec![None],
            Ok(Some(n)) if n > room => return None,
            Ok(Some(n)) => (1..=n).map(Some).collect(),
        };
        for number in numbers {
            let mut node = child(number);
            node.pin = pins.get(&node.path).copied();
            let found = resolve(find, c, &parameters, scope(Some(number.unwrap_or(1))), &mut node);
            out.push(match found {
                Ok(m) => (m, node),
                Err(e) => (None, Node { state: State::Failed(e), ..node }),
            });
        }
        if out.len() > room {
            return None;
        }
    }
    Some(out)
}

/// Fills in `node`, the component `c` with the number of `scope`, and finds its macro; none if it is switched off.
fn resolve<'a>(find: Find<'_, 'a>, c: &Component, parameters: &[Parameter], mut scope: Scope, node: &mut Node) -> Result<Option<&'a Macro>, String> {
    let on = match node.pin {
        Some(pin) => pin != Pin::Off,
        None => c.enable.trim().is_empty() || result(&c.enable, &mut scope)?.truth(),
    };
    let name = match choice(c, parameters) {
        Ok(None) => Ok(c.macro_name.clone()),
        Ok(Some(p)) => p.check(scope.values.values.get(&p.name).map_or("", String::as_str)),
        Err(e) => Err(e),
    };
    if !on {
        node.macro_name = name.unwrap_or_else(|_| c.macro_name.clone());
        node.state = State::Off;
        return Ok(None);
    }
    node.macro_name = name?;
    for (name, rule) in &c.values {
        node.given.insert(name.clone(), text_of(rule, &mut scope)?);
    }
    for (aspect, rule) in &c.structure {
        known_aspect(aspect)?;
        let text = text_of(rule, &mut scope)?.trim().to_string();
        if !text.is_empty() {
            node.structure.insert(aspect.clone(), text);
        }
    }
    macro_named(find, &node.macro_name).map(Some)
}

fn text_of(rule: &str, scope: &mut Scope) -> Result<String, String> {
    let text = result(rule, scope)?.text();
    if text.len() > LONGEST { Err(tr_fmt!("The value is longer than {} characters", LONGEST)) } else { Ok(text) }
}

/// What is wrong with the components of `m` and the macros its parameters choose, whatever the values. `find` has to
/// give `m` itself as it is now.
pub fn problems(find: Find, m: &Macro) -> Vec<String> {
    let parameters = m.parameter_list();
    let mut out = Vec::new();
    for name in m.parameters.iter().filter(|p| p.kind == ParameterKind::Macro).flat_map(|p| &p.values) {
        out.extend(macro_named(find, name.trim()).err());
    }
    if m.components.is_empty() {
        return out;
    }
    out.extend(whole(m).err());
    if parameters.iter().any(|p| p.name == INDEX) {
        out.push(tr("A macro with components has no parameter index: it is the number of the component").into());
    }
    for (i, c) in m.components.iter().enumerate() {
        let mut wrong = Vec::new();
        if !inputs::valid_name(&c.key) {
            wrong.push(tr("The key has to be lowercase letters, digits and _, and no word of the format language").to_string());
        }
        if m.components[..i].iter().any(|o| o.key == c.key) {
            wrong.push(tr("The key is there twice").into());
        }
        let rules = [(&c.count, false), (&c.enable, true)].into_iter().filter(|(rule, _)| !rule.trim().is_empty());
        for (rule, numbered) in rules.chain(c.values.values().chain(c.structure.values()).map(|rule| (rule, true))) {
            match format_lang::parse(rule) {
                Err(e) => wrong.push(tr_fmt!("Expression {}: {}", rule, e)),
                Ok(expr) => {
                    let known = |n: &str| n == PART || (numbered && n == INDEX) || parameters.iter().any(|p| p.name == n);
                    wrong.extend(format_lang::names(&expr).into_iter().filter(|n| !known(n)).map(|n| tr_fmt!("{} is no parameter of the macro", n)));
                }
            }
        }
        wrong.extend(c.structure.keys().filter_map(|aspect| known_aspect(aspect).err()));
        match candidates(c, &parameters) {
            Err(e) => wrong.push(e),
            Ok(names) => {
                let found: Vec<Result<&Macro, String>> = names.iter().map(|name| macro_named(find, name)).collect();
                wrong.extend(found.iter().filter_map(|m| m.clone().and_then(whole).err()));
                // Of several macros each takes what it knows.
                if found.iter().all(|m| m.is_ok()) {
                    let taken = |name: &str| found.iter().flatten().any(|m| m.takes(name));
                    wrong.extend(c.values.keys().filter(|name| !taken(name)).map(|name| tr_fmt!("{} is no parameter of the macro {}", name, names.join(", "))));
                }
            }
        }
        out.extend(wrong.into_iter().map(|w| tr_fmt!("Component {}: {}", c.key, w)));
    }
    out.extend(way_back(find, m).map(|way| in_itself(way.iter().map(String::as_str))));
    let mut seen = std::collections::BTreeSet::new();
    out.retain(|p| seen.insert(p.clone()));
    out
}

/// The macros `root` can contain whatever its values, itself first and each once, and the names of those `find` does
/// not have.
pub fn reached<'a>(find: Find<'_, 'a>, root: &str) -> (Vec<&'a Macro>, Vec<String>) {
    let (mut there, mut missing) = (Vec::new(), Vec::new());
    let mut names = vec![root.to_string()];
    let mut seen: std::collections::BTreeSet<String> = names.iter().cloned().collect();
    let mut at = 0;
    while let Some(name) = names.get(at).cloned() {
        at += 1;
        let Some(m) = find(&name) else {
            missing.push(name);
            continue;
        };
        there.push(m);
        let parameters = m.parameter_list();
        let chosen = m.parameters.iter().filter(|p| p.kind == ParameterKind::Macro).flat_map(|p| p.values.iter().map(|v| v.trim()));
        let named = m.components.iter().filter_map(|c| candidates(c, &parameters).ok()).flatten();
        names.extend(chosen.chain(named).filter(|name| seen.insert(name.to_string())).map(str::to_string));
    }
    (there, missing)
}

/// The parameter that chooses the macro of `c`; `None` if it names one.
fn choice<'p>(c: &Component, parameters: &'p [Parameter]) -> Result<Option<&'p Parameter>, String> {
    let Some(name) = c.macro_name.trim().strip_prefix('{').and_then(|n| n.strip_suffix('}')) else { return Ok(None) };
    let chooses = |p: &&Parameter| p.name == name && p.kind == ParameterKind::Macro && !p.values.is_empty();
    parameters.iter().find(chooses).map(Some).ok_or_else(|| tr_fmt!("{} is no parameter that chooses a macro from a list", name))
}

/// The names of the macros `c` can be.
fn candidates<'p>(c: &'p Component, parameters: &'p [Parameter]) -> Result<Vec<&'p str>, String> {
    Ok(match choice(c, parameters)? {
        None => vec![c.macro_name.as_str()],
        Some(p) => p.values.iter().map(|v| v.trim()).collect(),
    })
}

fn macro_named<'a>(find: Find<'_, 'a>, name: &str) -> Result<&'a Macro, String> {
    find(name).ok_or_else(|| tr_fmt!("No macro named {}", name))
}

/// Refuses a macro that is a part of a page, as nothing says where on a page it goes, and one of several pages.
fn whole(m: &Macro) -> Result<(), String> {
    m.one_drawing()?;
    let drawn = !m.clip.is_empty() || m.variants.iter().any(|v| !v.clip.is_empty());
    if m.kind == MacroKind::Page || !drawn {
        Ok(())
    } else {
        Err(tr_fmt!("The macro {} is a part of a page: components are macros of a whole page, or macros without a drawing that only contain others", m.name))
    }
}

pub(super) fn known_aspect(key: &str) -> Result<(), String> {
    let keys = Aspect::ALL.map(|a| a.key());
    if keys.contains(&key) { Ok(()) } else { Err(tr_fmt!("{} is no structure identifier: {}", key, keys.join(", "))) }
}

fn in_itself<'n>(way: impl Iterator<Item = &'n str>) -> String {
    tr_fmt!("The macro contains itself: {}", way.collect::<Vec<_>>().join(" / "))
}

/// The names from `m` through its components back to itself, with every macro they can be.
fn way_back(find: Find, m: &Macro) -> Option<Vec<String>> {
    // Each macro that is reached, with the one that contains it.
    let mut from: BTreeMap<String, String> = BTreeMap::new();
    let mut open = vec![m];
    while let Some(at) = open.pop() {
        let parameters = at.parameter_list();
        for name in at.components.iter().filter_map(|c| candidates(c, &parameters).ok()).flatten() {
            if name == m.name {
                let mut way = vec![m.name.clone(), at.name.clone()];
                while let Some(up) = way.last().and_then(|last| from.get(last)) {
                    way.push(up.clone());
                }
                way.reverse();
                return Some(way);
            }
            if !from.contains_key(name) {
                from.insert(name.to_string(), at.name.clone());
                open.extend(find(name));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests;
