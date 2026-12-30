//! The symbols that stand for the functions of a part.

use super::Project;
use crate::symlib::library_key;
use openecraft_parts::{variant, FunctionSymbol, FunctionTemplate, Part};
use serde::Serialize;

/// Why a symbol of the project cannot stand for a part or a function ([`part_symbol_as`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Mismatch {
    /// The project has no symbol of the key.
    Unknown,
    /// The symbol's connection points (given) are those of no function of the part.
    Pins(Vec<String>),
}

/// A symbol of the project (a drawn or imported one) placed for a part and its
/// connection point designations: the symbol's own when they are those of one of the
/// part's functions, in any order; the function's when the symbol names none of its
/// as many points. A part whose functions name no connection points takes any symbol.
pub fn part_symbol_as(prj: &Project, part: &Part, key: &str) -> Result<(&'static str, Vec<String>), Mismatch> {
    symbol_for_functions(prj, &part.functions, key)
}

fn symbol_for_functions(prj: &Project, functions: &[FunctionTemplate], key: &str) -> Result<(&'static str, Vec<String>), Mismatch> {
    let def = prj.symbol(key).ok_or(Mismatch::Unknown)?;
    let own: Vec<String> = def.pins.iter().map(|p| p.label.trim().to_string()).collect();
    let functions: Vec<Vec<String>> = functions.iter().map(|f| f.pin_list()).filter(|p| !p.is_empty()).collect();
    if functions.is_empty() {
        return Ok((def.key, own));
    }
    let sorted = |pins: &[String]| {
        let mut pins = pins.to_vec();
        pins.sort();
        pins
    };
    if own.iter().all(String::is_empty) {
        if let Some(pins) = functions.into_iter().find(|f| f.len() == own.len()) {
            return Ok((def.key, pins));
        }
    } else if functions.iter().any(|f| sorted(f) == sorted(&own)) {
        return Ok((def.key, own));
    }
    Err(Mismatch::Pins(own))
}

/// The symbol `key` of the project for the one function `f`, as [`part_symbol_as`]; a symbol with as many
/// connection points of other designations takes those of the function, which lists them in the order of the symbol.
pub fn function_symbol(prj: &Project, f: &FunctionTemplate, key: &str) -> Result<(&'static str, Vec<String>), Mismatch> {
    symbol_for_functions(prj, std::slice::from_ref(f), key).or_else(|e| match (&e, prj.symbol(key)) {
        (Mismatch::Pins(own), Some(def)) if own.len() == f.pin_list().len() => Ok((def.key, f.pin_list())),
        _ => Err(e),
    })
}

/// Whether the symbol the function `f` of `part` names can be placed: a symbol variant of the part or a symbol of
/// the project, with as many connection points.
pub fn check_function_symbol(prj: &Project, part: &Part, f: &FunctionTemplate) -> Result<(), Mismatch> {
    if part.function_variant(f).is_some() {
        return Ok(());
    }
    match (function_symbol(prj, f, &f.symbol), part.eplan_variant(&f.symbol)) {
        (Err(Mismatch::Unknown), Some(v)) => Err(Mismatch::Pins(v["symbol"]["pins"].as_array().into_iter().flatten().map(|p| p["label"].as_str().unwrap_or_default().to_string()).collect())),
        (found, _) => found.map(drop),
    }
}

/// A part of the project that names a symbol ([`symbol_users`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SymbolUser {
    /// The part number.
    pub part: String,
    /// The functions that name it, counted from 1.
    pub functions: Vec<usize>,
    /// It is the symbol of the part ([`Part::symbol`]).
    pub symbol: bool,
    /// It is the symbol of the part on installation plans ([`Part::plan_symbol`]).
    pub plan_symbol: bool,
}

/// The parts of the project that name the symbol `key`, at any scale. A function that names a symbol variant of its
/// part is left out: the part brings that symbol itself. What a variant inherits is listed with its base.
pub fn symbol_users(prj: &Project, key: &str) -> Vec<SymbolUser> {
    let named = |symbol: &str| library_key(symbol.trim()) == key;
    let user = |p: &Part| {
        let mut functions: Vec<usize> = p.functions.iter().zip(1..).filter(|(f, _)| named(&f.symbol)).map(|(_, n)| n).collect();
        if !functions.is_empty() {
            let whole = variant::resolve(p, &|n| prj.parts.iter().find(|b| b.number == n));
            functions.retain(|n| whole.function_variant(&p.functions[n - 1]).is_none());
        }
        let user = SymbolUser { part: p.number.clone(), functions, symbol: named(&p.symbol), plan_symbol: named(&p.plan_symbol) };
        (!user.functions.is_empty() || user.symbol || user.plan_symbol).then_some(user)
    };
    prj.parts.iter().filter_map(user).collect()
}

/// The symbols a function of a part can name in the part editor: the built-in ones and those of the project, but
/// the retired ones and the symbol variants, which are the parts' own.
pub fn function_symbols(prj: &Project) -> Vec<FunctionSymbol> {
    let own = prj.own_symbols().into_iter().filter(|u| !u.retired && u.key.starts_with(crate::symlib::PREFIX) && !u.key.starts_with("user:ema:")).map(|u| u.key.as_str());
    let offered = |key: &str| {
        let (def, kind) = (prj.symbol(key)?, prj.symbol_kind(key)?);
        Some(FunctionSymbol { key: def.key, name: def.name, kind, points: def.pins.len() })
    };
    crate::symbols::library().iter().map(|d| d.key).chain(own).filter_map(offered).collect()
}

#[cfg(test)]
mod tests;
