//! The checks of the project's parts (roadmap F13.9): numbers given twice, faulty properties and one ERP or PDM
//! number on several parts. What a property may be is said by the quality gate of the parts
//! ([`openecraft_core::parts::quality`]); a finding names its part ([`Issue::of_parts`]).

use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::Project;
use openecraft_core::parts::{check_function_symbol, quality, stored_part, variant, Mismatch};
use openecraft_i18n::tr_const;
use std::collections::BTreeMap;

/// The texts of the quality gate about the properties of one part, with the number of the part before them.
const PROPERTIES: &[&str] = &[
    tr_const!("Part {}: the part number is missing"),
    tr_const!("Part {}: the description is missing"),
    tr_const!("Part {}: the manufacturer is missing"),
    tr_const!("Part {}: the manufacturer '{}' is spelled '{}' in the other parts"),
    tr_const!("Part {}: the width {} is not plausible"),
    tr_const!("Part {}: the height {} is not plausible"),
    tr_const!("Part {}: the depth {} is not plausible"),
    tr_const!("Part {}: the weight {} is not plausible"),
    tr_const!("Part {}: the price {} is not plausible"),
    tr_const!("Part {}: the voltage '{}' needs its unit, e.g. {}"),
    tr_const!("Part {}: the current '{}' needs its unit, e.g. {}"),
    tr_const!("Part {}: the power '{}' needs its unit, e.g. {}"),
    tr_const!("Part {}: the datasheet '{}' is neither a web address nor a file of the part"),
    tr_const!("Part {}: the archive address '{}' is no web address (http, https)"),
    tr_const!("Part {}: the part number '{}' holds a backslash"),
    tr_const!("Part {}: the part number '{}' starts or ends with '/'"),
    tr_const!("Part {}: the part number '{}' has an empty path segment"),
    tr_const!("Part {}: the part number '{}' has a path segment '.' or '..'"),
    tr_const!("Part {}: the part number '{}' holds a control character"),
    tr_const!("Part {}: the part number '{}' starts or ends with blanks"),
    tr_const!("Part {}: the current '{}' is far above power over voltage (about {} A): an inrush current?"),
    tr_const!("Part {}: the part is an accessory and cannot have accessories of its own"),
    tr_const!("Part {}: a discrepancy has no field"),
    tr_const!("Part {}: the discrepancy field '{}' holds a control character"),
    tr_const!("Part {}: the discrepancy field '{}' is no field of a part"),
    tr_const!("Part {}: the discrepancy field '{}' is given twice"),
    tr_const!("Part {}: the discrepancy of '{}' has no sources"),
    tr_const!("Part {}: a source of the discrepancy '{}' has no value"),
    tr_const!("Part {}: a source value of the discrepancy '{}' holds a control character"),
    tr_const!("Part {}: the source of the discrepancy '{}' holds a control character"),
    tr_const!("Part {}: the source address '{}' is no web address (http, https)"),
    tr_const!("Part {}: a source address is longer than {} characters"),
    tr_const!("Part {}: more than {} discrepancies"),
    tr_const!("Part {}: the discrepancy of '{}' has more than {} sources"),
    tr_const!("Part {}: the discrepancy of '{}' has no reason"),
    tr_const!("Part {}: the retrieval date '{}' is no date (YYYY-MM-DD)"),
];

/// The text of [`PROPERTIES`] for the text `template` of the quality gate; none for one that is not about a
/// property (a number given twice) or asks more than a project needs (the order number in the part number).
fn property_text(template: &str) -> Option<&'static str> {
    PROPERTIES.iter().copied().find(|t| t.strip_prefix("Part {}: ") == Some(template))
}

/// One finding for every faulty property of a part; a missing one is a note. A variant that takes fields from its
/// base is checked with them.
pub(super) fn check_properties(prj: &Project) -> Vec<Issue> {
    let whole = prj.parts.iter().any(|p| p.inherits()).then(|| prj.parts.iter().map(|p| variant::resolve(p, &|n| stored_part(prj, None, n)).into_owned()).collect::<Vec<_>>());
    // Two faults of one kind of a part (two list prices) are told apart by their place.
    let mut met: BTreeMap<(usize, &str), usize> = BTreeMap::new();
    quality::check_parts(whole.as_deref().unwrap_or(&prj.parts), false)
        .into_iter()
        .filter_map(|(i, f)| {
            let number = prj.parts[i].number.clone();
            let severity = if f.template.ends_with("is missing") { Severity::Info } else { Severity::Warning };
            let args = std::iter::once(number.clone()).chain(f.args).collect();
            let id = prj.library_id("part", &number);
            let nth = met.entry((i, f.template)).or_default();
            *nth += 1;
            let by = if *nth == 1 { id } else { format!("{id}#{nth}") };
            Some(Issue::new(severity, property_text(f.template)?, args, None).discriminated(by).of_parts([number]))
        })
        .collect()
}

/// The part numbers several parts of the project have, with how many and the library ID.
pub(super) fn given_twice(prj: &Project) -> Vec<(String, String, usize)> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    // One without a number is a finding of its own (`check_properties`).
    for p in prj.parts.iter().filter(|p| !p.number.trim().is_empty()) {
        *counts.entry(&p.number).or_default() += 1;
    }
    counts.into_iter().filter(|(_, n)| *n > 1).map(|(number, n)| (prj.library_id("part", number), number.to_string(), n)).collect()
}

pub(super) fn check_twice(found: &[(String, String, usize)]) -> Vec<Issue> {
    found.iter().map(|(id, number, n)| openecraft_core::issue!(Severity::Warning, None, "{} parts have the part number {}", n, number).discriminated(id).of_parts([number.clone()])).collect()
}

/// A number of another system: that it is one of the ERP system (else of the PDM system), the number and the parts
/// that have it, by library ID and part number.
type SystemNumber = (bool, String, Vec<(String, String)>);

/// The ERP and PDM numbers several parts have. A part without an ERP number of its own has the one an import from the
/// ERP system gave it (`Integration::items`).
pub(super) fn system_numbers(prj: &Project) -> Vec<SystemNumber> {
    let mut found: BTreeMap<(bool, &str), BTreeMap<&str, String>> = BTreeMap::new();
    for p in &prj.parts {
        let linked = prj.integration.items.get(&p.number).map_or("", |i| i.erp_number.as_str());
        let erp = if p.erp_number.trim().is_empty() { linked } else { &p.erp_number };
        for (of_erp, number) in [(true, erp.trim()), (false, p.pdm_number.trim())] {
            if !number.is_empty() {
                found.entry((of_erp, number)).or_default().insert(&p.number, prj.library_id("part", &p.number));
            }
        }
    }
    found.into_iter().filter(|(_, parts)| parts.len() > 1).map(|((erp, number), parts)| (erp, number.to_string(), parts.into_iter().map(|(n, id)| (id, n.to_string())).collect())).collect()
}

pub(super) fn check_system_numbers(found: &[SystemNumber]) -> Vec<Issue> {
    found
        .iter()
        .map(|(erp, number, parts)| {
            let numbers: Vec<String> = parts.iter().map(|(_, n)| n.clone()).collect();
            let mut ids: Vec<&str> = parts.iter().map(|(id, _)| id.as_str()).collect();
            ids.sort_unstable();
            let issue = match erp {
                true => openecraft_core::issue!(Severity::Warning, None, "The parts {} have the same ERP number {}", numbers.join(", "), number),
                false => openecraft_core::issue!(Severity::Warning, None, "The parts {} have the same PDM number {}", numbers.join(", "), number),
            };
            issue.discriminated(ids.join("+")).of_parts(numbers)
        })
        .collect()
}

/// A function whose symbol cannot be placed: the library ID and the number of the part, the function (its number and
/// connection points), the symbol and whether the project has it (with other connection points).
type FaultySymbol = (String, String, String, String, bool);

/// The functions of the project's parts that name a symbol the project cannot place. What a variant inherits is
/// reported with its base.
pub(super) fn faulty_symbols(prj: &Project) -> Vec<FaultySymbol> {
    let mut out = Vec::new();
    for p in prj.parts.iter().filter(|p| p.functions.iter().any(|f| !f.symbol.is_empty())) {
        let whole = variant::resolve(p, &|n| stored_part(prj, None, n));
        for (f, n) in p.functions.iter().zip(1..).filter(|(f, _)| !f.symbol.is_empty()) {
            if let Err(e) = check_function_symbol(prj, &whole, f) {
                let function = if f.pins.trim().is_empty() { n.to_string() } else { format!("{n} ({})", f.pins.trim()) };
                out.push((prj.library_id("part", &p.number), p.number.clone(), function, f.symbol.clone(), e != Mismatch::Unknown));
            }
        }
    }
    out
}

pub(super) fn check_symbols(found: &[FaultySymbol]) -> Vec<Issue> {
    found
        .iter()
        .map(|(id, number, function, symbol, known)| {
            let issue = match known {
                false => openecraft_core::issue!(Severity::Warning, None, "Part {}, function {}: the project has no symbol {}", number, function, symbol),
                true => openecraft_core::issue!(Severity::Warning, None, "Part {}, function {}: the symbol {} has another number of connection points", number, function, symbol),
            };
            issue.discriminated(format!("{id}#{function}")).of_parts([number.clone()])
        })
        .collect()
}

#[cfg(test)]
mod tests;
