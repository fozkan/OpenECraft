//! Configurations (roadmap 2.24): a macro with components and the values somebody gave it, kept by the project
//! ([`crate::model::config::Configuration::instances`]). The project also keeps every macro one can contain, but those
//! its standards hold, so the tree of a configuration is resolved without a macro library.

use super::components::{instance_tree, known_aspect, problems, reached, Node, State};
use super::MacroClassExt;
use crate::macros::{self, Macro, MacroLibrary};
use crate::model::config::{ConfigInstance, Pin};
use crate::model::macro_class::Values;
use crate::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};

/// Values to set by name; `None` takes one back.
pub type Given = BTreeMap<String, Option<String>>;

/// The tree of the configuration `i`, from the macros the project has itself ([`macros::of_project`]).
pub fn tree(prj: &Project, i: &ConfigInstance) -> Result<Vec<Node>, String> {
    let root = macros::of_project(prj, &i.macro_name).ok_or_else(|| tr_fmt!("No macro named {}", i.macro_name))?;
    instance_tree(&|name| macros::of_project(prj, name), root, i)
}

/// The macros of the project the configuration `i` can contain, its own first.
pub fn contained<'a>(prj: &'a Project, i: &ConfigInstance) -> Vec<&'a Macro> {
    reached(&|name| macros::of_project(prj, name), &i.macro_name).0
}

/// The macros the configuration `i` can contain and the project does not have.
pub fn missing(prj: &Project, i: &ConfigInstance) -> Vec<String> {
    reached(&|name| macros::of_project(prj, name), &i.macro_name).1
}

/// The pins of `i` whose component is not in its `tree`. One below a component that is switched off or fails is not
/// among them: nothing says what is there.
pub fn gone_pins<'i>(tree: &[Node], i: &'i ConfigInstance) -> Vec<&'i str> {
    let below = |path: &str, n: &Node| match (&n.state, path.strip_prefix(n.path.as_str())) {
        (State::On, _) | (_, None) => false,
        // The number of components fails: the node stands for all of them.
        (State::Failed(_), Some(rest)) if rest.starts_with('[') => true,
        (_, Some(rest)) => n.path.is_empty() || rest.starts_with('/'),
    };
    // The page of a detached component stays the user's when the component is gone.
    let pins = i.pins.iter().filter(|(_, pin)| **pin != Pin::Detached).map(|(path, _)| path.as_str());
    pins.filter(|path| !tree.iter().any(|n| n.path == *path || below(path, n))).collect()
}

/// Adds the configuration `name` of the macro `macro_name` and gives its id. The project keeps the macro with every one
/// it can contain, each as [`macros::find`] gives it; one of a standard stays there alone. Refused without a change
/// when one of them is missing or wrong, or for values the macro does not take.
pub fn create(prj: &mut Project, lib: &MacroLibrary, name: &str, macro_name: &str) -> Result<u64, String> {
    let (name, macro_name) = (name.trim(), macro_name.trim());
    if name.is_empty() {
        return Err(tr("The configuration needs a name").into());
    }
    if prj.configuration.instances.iter().any(|i| i.name == name) {
        return Err(tr_fmt!("There is already a configuration {}", name));
    }
    let find = |name: &str| macros::find(prj, lib, name);
    find(macro_name).ok_or_else(|| tr_fmt!("No macro named {}", macro_name))?;
    let (all, _) = reached(&find, macro_name);
    let wrong: Vec<String> = all.iter().flat_map(|m| problems(&find, m).into_iter().map(|p| tr_fmt!("Macro {}: {}", m.name, p))).collect();
    if !wrong.is_empty() {
        return Err(wrong.join("\n"));
    }
    let all: Vec<Macro> = all.into_iter().cloned().collect();
    for m in &all {
        macros::put(prj, m);
    }
    let id = prj.new_id();
    prj.configuration.instances.push(ConfigInstance { id, name: name.into(), macro_name: macro_name.into(), ..Default::default() });
    Ok(id)
}

/// Gives the configuration `id` the values and structure identifiers `values` and `structure` on top of those it has.
/// Refused for names and values its macro does not take, and when it then has too many components; a component that
/// fails is shown by [`tree`].
pub fn set_values(prj: &mut Project, id: u64, values: &Given, structure: &Given) -> Result<(), String> {
    let mut i = prj.configuration.instance(id).cloned().unwrap_or_default();
    let root = macros::of_project(prj, &i.macro_name).ok_or_else(|| tr_fmt!("No macro named {}", i.macro_name))?;
    // One the macro had before it was updated can still be taken back.
    if let Some(name) = values.iter().find(|(name, value)| !root.takes(name) && (value.is_some() || !i.values.contains_key(*name))).map(|(name, _)| name) {
        return Err(tr_fmt!("{} is no parameter of the macro", name));
    }
    for aspect in structure.keys() {
        known_aspect(aspect)?;
    }
    let parameters = root.parameter_list();
    // A blank parameter is none given, a blank placeholder is left blank.
    merge(&mut i.values, values, |name| parameters.iter().any(|p| p.name == *name));
    merge(&mut i.structure, structure, |_| true);
    root.complete(&i.values).map_err(|e| tr_fmt!("Macro {}: {}", root.name, e))?;
    if let Some(State::Failed(e)) = tree(prj, &i)?.first().map(|n| &n.state) {
        return Err(tr_fmt!("Macro {}: {}", root.name, e));
    }
    if let Some(at) = prj.configuration.instances.iter_mut().find(|x| x.id == id) {
        *at = i;
    }
    Ok(())
}

fn merge(to: &mut Values, set: &Given, no_blank: impl Fn(&String) -> bool) {
    for (name, value) in set {
        match value.as_ref().map(|v| v.trim()).filter(|v| !v.is_empty() || !no_blank(name)) {
            Some(value) => to.insert(name.clone(), value.into()),
            None => to.remove(name),
        };
    }
}

/// Pins the component `path` of the configuration `id`; `None` takes the pin away, also one whose component is gone.
pub fn pin(prj: &mut Project, id: u64, path: &str, pin: Option<Pin>) -> Result<(), String> {
    let mut i = prj.configuration.instance(id).cloned().unwrap_or_default();
    let known = match pin {
        Some(_) => tree(prj, &i)?.iter().any(|n| n.path == path),
        None => i.pins.contains_key(path),
    };
    if !known {
        return Err(if pin.is_some() { tr_fmt!("The configuration {} has no component {}", i.name, path) } else { tr_fmt!("The component {} is not pinned", path) });
    }
    match pin {
        Some(pin) => i.pins.insert(path.into(), pin),
        None => i.pins.remove(path),
    };
    // One that is pinned on can bring more components than there may be.
    tree(prj, &i)?;
    if let Some(at) = prj.configuration.instances.iter_mut().find(|x| x.id == id) {
        *at = i;
    }
    Ok(())
}

/// After the project took newer macros of `lib`: it keeps what its configurations can contain now, a macro named in
/// `newer` and one it lacks as `lib` has it. One its standards decide on is that of the standard.
pub(crate) fn follow(prj: &mut Project, lib: &MacroLibrary, newer: &BTreeSet<&str>) {
    let roots: BTreeSet<String> = prj.configuration.instances.iter().map(|i| i.macro_name.clone()).collect();
    for root in roots {
        let find = |name: &str| {
            let kept = macros::of_project(prj, name);
            lib.get(name).filter(|_| kept.is_none() || newer.contains(name)).or(kept)
        };
        let all: Vec<Macro> = reached(&find, &root).0.into_iter().cloned().collect();
        for m in &all {
            macros::put(prj, m);
        }
    }
}

#[cfg(test)]
mod tests;
