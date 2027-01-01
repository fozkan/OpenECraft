//! Changing one value of a macro after another, as the fields of a placed macro do: the values that have a
//! combination, and what a chosen one does to the others.

use super::{fits, MacroClassExt, VARIANT};
use crate::macros::{Macro, MacroExt};
use crate::model::macro_class::{Parameter, Values};
use crate::model::macros::ValueSet;
use std::collections::BTreeSet;

/// The values of `p` that a combination of `m` has, whatever the other parameters are; empty: every one of its kind.
pub fn offered(m: &Macro, p: &Parameter) -> Vec<String> {
    if m.combinations.is_empty() || m.combinations.iter().any(|c| !c.values.contains_key(&p.name)) {
        return p.values.clone();
    }
    let mut raw: Vec<&String> = Vec::new();
    let mut there: Vec<String> = Vec::new();
    for value in m.combinations.iter().filter_map(|c| c.values.get(&p.name)) {
        if raw.contains(&value) {
            continue;
        }
        raw.push(value);
        if let Some(value) = p.check(value).ok().filter(|v| !there.contains(v)) {
            there.push(value);
        }
    }
    if p.values.is_empty() {
        return there;
    }
    p.values.iter().filter(|v| p.check(v).is_ok_and(|v| there.contains(&v))).cloned().collect()
}

/// The values to give `m` when `value` is chosen for its parameter `name` beside those `given` (none: it is not given any
/// more). A value given before that no combination has with the new one gives way. When several combinations are left
/// and the defaults do not decide, the values in effect until now do, then the first combination.
pub fn choose(m: &Macro, given: &Values, name: &str, value: Option<&str>) -> Values {
    let mut all = given.clone();
    let Some(value) = value.filter(|v| !v.trim().is_empty()) else {
        all.remove(name);
        return all;
    };
    all.insert(name.into(), value.into());
    let parameters = m.parameter_list();
    let fitting = |values: &Values| m.combinations.iter().find(|c| fits(&parameters, c, values));
    let mut chosen = all.clone();
    chosen.retain(|n, _| n == name || !parameters.iter().any(|p| p.name == *n));
    if fitting(&chosen).is_none() {
        // No combinations at all, or none with this value: the macro tells why it is refused.
        return all;
    }
    let add = |chosen: &mut Values, from: &Values, enough: bool| {
        for p in &parameters {
            if enough && m.complete(chosen).is_ok() {
                return;
            }
            let Some(value) = from.get(&p.name).filter(|v| !v.trim().is_empty() && !chosen.contains_key(&p.name)) else { continue };
            chosen.insert(p.name.clone(), value.clone());
            if fitting(chosen).is_none() {
                chosen.remove(&p.name);
            }
        }
    };
    add(&mut chosen, given, false);
    add(&mut chosen, &m.complete(given).map(|c| c.values).unwrap_or_default(), true);
    if let Some(row) = fitting(&chosen) {
        add(&mut chosen, &row.values, true);
    }
    chosen
}

/// A value set of a macro beside the values it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetChoice {
    pub name: String,
    /// The values with the set ([`with_set`]).
    pub values: Values,
    /// Why the macro refuses them; none: the set fits.
    pub refused: Option<String>,
    /// How many values the set gives; none: it leaves all of them open.
    pub gives: usize,
}

/// The values to give `m` with its value set `set` in place of those `given`: a parameter the set leaves open follows
/// from the others, the drawing and a placeholder the set leaves open stay. Blank is open, as the list of the sets
/// writes it, and a name the macro does not read any more counts for nothing.
pub fn with_set(m: &Macro, given: &Values, set: &ValueSet) -> Values {
    with(m, &read_names(m), given, set)
}

/// The names of the values `m` reads ([`MacroClassExt::takes`]).
fn read_names(m: &Macro) -> BTreeSet<String> {
    let drawn = m.variant_names().into_iter().filter_map(|v| m.drawn(&v));
    m.parameter_list().into_iter().map(|p| p.name).chain(drawn.flat_map(|m| m.placeholders())).collect()
}

fn with(m: &Macro, names: &BTreeSet<String>, given: &Values, set: &ValueSet) -> Values {
    let parameters = m.parameter_list();
    let parameter = |name: &String| parameters.iter().any(|p| p.name == *name);
    let read = |name: &String| names.contains(name) || set.values.values().any(|v| v.contains(&format!("{{{name}}}")));
    let mut all: Values = given.iter().filter(|(name, _)| *name == VARIANT || !parameter(name)).map(|(n, v)| (n.clone(), v.clone())).collect();
    all.extend(set.values.iter().filter(|(name, value)| !value.trim().is_empty() && read(name)).map(|(n, v)| (n.clone(), v.clone())));
    all
}

/// The value sets of `m` beside the values `given`. The variant asked for of `m` counts.
pub fn value_sets(m: &Macro, given: &Values) -> Vec<SetChoice> {
    let names = read_names(m);
    let choice = |set: &ValueSet| {
        let values = with(m, &names, given, set);
        let gives = set.values.values().filter(|v| !v.trim().is_empty()).count();
        SetChoice { name: set.name.clone(), refused: m.complete(&values).err(), values, gives }
    };
    m.value_sets.iter().map(choice).collect()
}

#[cfg(test)]
mod tests;
