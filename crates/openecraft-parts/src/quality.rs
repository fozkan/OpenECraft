//! The quality gate of parts: the automated checks a part passes before it reaches the
//! users of a parts database. The parts server runs them on the suggestions of its users;
//! the other ways parts come in (catalogs, imports, pull requests) are to run the same
//! ones (#1071), so a new check belongs here and not at one of the callers. [`problems`] checks
//! one part; [`check_parts`] a set of them (a catalog, a parts folder, an import) and adds the
//! checks that need the others and the warnings.
//!
//! The licence is asked for the shared parts of OpenECraft only (`shared`): the catalogs shipped
//! in its repository and what is offered to them. Whoever runs a server or keeps parts of their
//! own decides alone what they hold. A catalog id does not tell them apart (every server has the
//! bundled `abb` and adds parts of its own to it), so the caller says which it is: the tests over
//! the bundled catalogs, a parts server set up for the shared parts, `check_parts` when asked.
//! Shared parts also need an order number, a type number and a part number made from them;
//! parts of one's own may stay incomplete, and [`check_parts`] then reports those findings as
//! warnings so the part can still be entered and saved.

use crate::{Manufacturers, Part, BUILT_IN};
use serde::Serialize;
use std::collections::BTreeMap;

/// The units a voltage, a current and a power may be given in: also the current of a switch
/// for inductive loads (`10 AX`), the peak power of a PV module (`405 Wp`) and the energy of a
/// storage, its power by which it is chosen (`4.8 kWh`).
const VOLTAGE: &[&str] = &["V", "mV", "kV", "VAC", "VDC", "Vac", "Vdc"];
const CURRENT: &[&str] = &["A", "mA", "µA", "kA", "AAC", "ADC", "AX"];
const POWER: &[&str] = &["W", "mW", "kW", "MW", "VA", "kVA", "MVA", "var", "kvar", "Mvar", "hp", "HP", "PS", "Wp", "kWp", "Wh", "kWh", "MWh"];

/// Longest edge (mm), weight (kg) that can be meant.
const MAX_SIZE: f32 = 20_000.0;
const MAX_WEIGHT: f32 = 20_000.0;

/// A current more than this many times the highest power over the lowest voltage is not what
/// the part draws (an inrush current, the rating of its contacts).
const CURRENT_FACTOR: f64 = 10.0;

/// How bad a finding is: an error keeps a part out where the route can refuse it (a suggestion
/// on the parts server, a pull request), a warning is only reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

/// The checks of [`check_parts`]: [`problems`] of one part, a number given twice, a number
/// differing only in case, two numbers that would share a file, the [`warnings`] and an accessory with
/// accessories of its own (roadmap F13.4).
pub const CHECKS: &[&str] = &["part", "duplicate", "number_case", "file_clash", "current_power", "accessory"];

/// The English texts of the findings of [`check_parts`], `{}` for their values: this crate
/// has no translations, the callers translate them where they show them (catalog of the
/// command line).
pub const TEXTS: &[&str] = &[
    MISSING_NUMBER,
    MISSING_DESCRIPTION,
    MISSING_MANUFACTURER,
    MISSING_LICENCE,
    SPELLING,
    WIDTH,
    HEIGHT,
    DEPTH,
    WEIGHT,
    PRICE,
    VOLTAGE_UNIT,
    CURRENT_UNIT,
    POWER_UNIT,
    DATASHEET,
    ARCHIVE,
    PREFIX_MISMATCH,
    MISSING_ORDER,
    MISSING_TYPE,
    MISSING_TYPE_NO_ORDER,
    ORDER_TYPE,
    ORDER_MISMATCH,
    ORDER_NO_DOT_TYPE,
    ORDER_NO_DOT,
    DISCREPANCY_FIELD,
    DISCREPANCY_FIELD_CONTROL,
    DISCREPANCY_FIELD_UNKNOWN,
    DISCREPANCY_FIELD_TWICE,
    DISCREPANCY_SOURCES,
    DISCREPANCY_VALUE,
    DISCREPANCY_VALUE_CONTROL,
    DISCREPANCY_SOURCE_CONTROL,
    DISCREPANCY_URL,
    DISCREPANCY_URL_LEN,
    DISCREPANCY_MANY,
    DISCREPANCY_SOURCES_MANY,
    DISCREPANCY_REASON,
    DISCREPANCY_DATE,
    TWICE,
    CASE,
    FILE_CLASH,
    DOTS,
    CONTROL,
    BLANKS,
    CURRENT_POWER,
    ACCESSORY_HOLDS,
];
const MISSING_NUMBER: &str = "the part number is missing";
const MISSING_DESCRIPTION: &str = "the description is missing";
const MISSING_MANUFACTURER: &str = "the manufacturer is missing";
const MISSING_LICENCE: &str = "the licence or source is missing";
const SPELLING: &str = "the manufacturer '{}' is spelled '{}' in the other parts";
const WIDTH: &str = "the width {} is not plausible";
const HEIGHT: &str = "the height {} is not plausible";
const DEPTH: &str = "the depth {} is not plausible";
const WEIGHT: &str = "the weight {} is not plausible";
const PRICE: &str = "the price {} is not plausible";
const VOLTAGE_UNIT: &str = "the voltage '{}' needs its unit, e.g. {}";
const CURRENT_UNIT: &str = "the current '{}' needs its unit, e.g. {}";
const POWER_UNIT: &str = "the power '{}' needs its unit, e.g. {}";
const DATASHEET: &str = "the datasheet '{}' is neither a web address nor a file of the part";
const ARCHIVE: &str = "the archive address '{}' is no web address (http, https)";
const PREFIX_MISMATCH: &str = "the part number '{}' starts with '{}', not with the manufacturer code '{}' of '{}': change the number to '{}.{}', or change the manufacturer to match the prefix '{}'";
const MISSING_ORDER: &str = "the order number is missing: fill in the manufacturer's ordering code; the part number is '{}', a dot and the order number";
const MISSING_TYPE: &str = "the type number is missing: fill in the product designation, or the order number '{}' if the manufacturer has no separate one";
const MISSING_TYPE_NO_ORDER: &str = "the type number is missing: fill in the product designation, or the order number if the manufacturer has no separate one";
const ORDER_TYPE: &str = "the part number '{}' uses the type number '{}' instead of the order number '{}': change the number to '{}.{}'";
const ORDER_MISMATCH: &str = "the part number '{}' has '{}' after the manufacturer prefix, not the order number '{}': change the number to '{}.{}'";
const ORDER_NO_DOT_TYPE: &str = "the part number '{}' is the type number '{}' and has no manufacturer prefix: change the number to '{}.{}'";
const ORDER_NO_DOT: &str = "the part number '{}' has no manufacturer prefix before the order number '{}': change the number to '{}.{}'";
const DISCREPANCY_FIELD: &str = "a discrepancy has no field";
const DISCREPANCY_FIELD_CONTROL: &str = "the discrepancy field '{}' holds a control character";
const DISCREPANCY_FIELD_UNKNOWN: &str = "the discrepancy field '{}' is no field of a part";
const DISCREPANCY_FIELD_TWICE: &str = "the discrepancy field '{}' is given twice";
const DISCREPANCY_SOURCES: &str = "the discrepancy of '{}' has no sources";
const DISCREPANCY_VALUE: &str = "a source of the discrepancy '{}' has no value";
const DISCREPANCY_VALUE_CONTROL: &str = "a source value of the discrepancy '{}' holds a control character";
const DISCREPANCY_SOURCE_CONTROL: &str = "the source of the discrepancy '{}' holds a control character";
const DISCREPANCY_URL: &str = "the source address '{}' is no web address (http, https)";
const DISCREPANCY_URL_LEN: &str = "a source address is longer than {} characters";
const DISCREPANCY_MANY: &str = "more than {} discrepancies";
const DISCREPANCY_SOURCES_MANY: &str = "the discrepancy of '{}' has more than {} sources";
const DISCREPANCY_REASON: &str = "the discrepancy of '{}' has no reason";
const DISCREPANCY_DATE: &str = "the retrieval date '{}' is no date (YYYY-MM-DD)";
const TWICE: &str = "the part number '{}' is given twice";
const CASE: &str = "the part number '{}' differs from '{}' only in case";
const FILE_CLASH: &str = "the part numbers '{}' and '{}' would have the same file";
const DOTS: &str = "the part number '{}' consists of dots only";
const CONTROL: &str = "the part number '{}' holds a control character";
const BLANKS: &str = "the part number '{}' starts or ends with blanks";
const CURRENT_POWER: &str = "the current '{}' is far above power over voltage (about {} A): an inrush current?";

const ACCESSORY_HOLDS: &str = "the part is an accessory and cannot have accessories of its own";

/// One finding of [`check_parts`]: its text in English and, to translate it where it is shown,
/// the text without its values and the values.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    pub severity: Severity,
    /// The check that found it: one of [`CHECKS`]; a parts folder adds the checks of its files.
    pub check: &'static str,
    /// The text of [`TEXTS`] (or of the caller's) with `{}` for each of `args`.
    #[serde(skip)]
    pub template: &'static str,
    #[serde(skip)]
    pub args: Vec<String>,
    /// The text in English, its values filled in.
    pub message: String,
}

impl Finding {
    pub fn new(severity: Severity, check: &'static str, template: &'static str, args: Vec<String>) -> Finding {
        Finding { severity, check, message: fill(template, &args), template, args }
    }

    pub fn error(check: &'static str, template: &'static str, args: Vec<String>) -> Finding {
        Finding::new(Severity::Error, check, template, args)
    }
}

/// `template` with its `{}` replaced by `args` in order.
pub fn fill(template: &str, args: &[String]) -> String {
    let mut pieces = template.split("{}");
    let mut out = pieces.next().unwrap_or_default().to_string();
    for (i, piece) in pieces.enumerate() {
        out.push_str(args.get(i).map_or("", String::as_str));
        out.push_str(piece);
    }
    out
}

/// The quality gate over a set of parts, with the index of the part each finding is about:
/// [`problems`] of every part, a manufacturer checked against the names of the EPLAN codes
/// ([`crate::tidy::MANUFACTURERS`]) and the most used spelling of the set, a number given twice
/// or in another case, and the [`warnings`]. `shared`: they are (offered to) the shared parts of
/// OpenECraft, which state their licence.
pub fn check_parts(parts: &[Part], shared: bool) -> Vec<(usize, Finding)> {
    check_parts_with(parts, shared, &BUILT_IN)
}

/// [`check_parts`] with the manufacturers of a parts database.
pub fn check_parts_with(parts: &[Part], shared: bool, makers: &Manufacturers) -> Vec<(usize, Finding)> {
    let known = spellings(parts, makers);
    let mut seen: BTreeMap<String, (usize, &str)> = BTreeMap::new();
    let mut files: BTreeMap<String, &str> = BTreeMap::new();
    let mut out = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        out.extend(texts(part, &known, shared).into_iter().map(|(text, args)| (i, Finding::error("part", text, args))));
        out.extend(consistency(part, shared, makers).into_iter().map(|finding| (i, finding)));
        let number = part.number.trim();
        if !number.is_empty() {
            match seen.get(&number.to_lowercase()) {
                Some((_, first)) if *first == number => out.push((i, Finding::error("duplicate", TWICE, vec![number.to_string()]))),
                Some((_, first)) => out.push((i, Finding::error("number_case", CASE, vec![number.to_string(), first.to_string()]))),
                None => {
                    seen.insert(number.to_lowercase(), (i, number));
                }
            }
            let file = crate::part_file::stem(number).to_lowercase();
            match files.get(&file) {
                Some(first) if *first != number => out.push((i, Finding::error("file_clash", FILE_CLASH, vec![first.to_string(), number.to_string()]))),
                Some(_) => {}
                None => {
                    files.insert(file, number);
                }
            }
        }
        out.extend(current_power(part).map(|args| (i, Finding::new(Severity::Warning, "current_power", CURRENT_POWER, args))));
        if part.accessory && !part.accessories.is_empty() {
            out.push((i, Finding::new(Severity::Warning, "accessory", ACCESSORY_HOLDS, Vec::new())));
        }
        out.extend(discrepancy_warnings(part).into_iter().map(|(text, args)| (i, Finding::new(Severity::Warning, "part", text, args))));
    }
    out
}

/// The spelling of each manufacturer: the name of its EPLAN code, else the one most parts of
/// the set use (the first in order on a tie).
fn spellings(parts: &[Part], makers: &Manufacturers) -> Vec<String> {
    let mut known: Vec<String> = makers.entries().map(|(_, name)| name.to_string()).collect();
    let mut counts: BTreeMap<String, BTreeMap<&str, usize>> = BTreeMap::new();
    for p in parts {
        let name = p.manufacturer.trim();
        if !name.is_empty() && !known.iter().any(|k| k.to_lowercase() == name.to_lowercase()) {
            *counts.entry(name.to_lowercase()).or_default().entry(name).or_default() += 1;
        }
    }
    for names in counts.values() {
        let most = names.values().max().copied().unwrap_or_default();
        known.extend(names.iter().find(|(_, n)| **n == most).map(|(name, _)| name.to_string()));
    }
    known
}

/// Values of `part` that are plausible by their units but not together, in English: a current
/// far above the highest power over the lowest voltage (the inrush current of a controller
/// given as its current), and discrepancies without a reason or with a retrieval date that
/// is no calendar day.
pub fn warnings(part: &Part) -> Vec<String> {
    current_power(part)
        .map(|args| fill(CURRENT_POWER, &args))
        .into_iter()
        .chain(discrepancy_warnings(part).into_iter().map(|(text, args)| fill(text, &args)))
        .collect()
}

/// The values of [`CURRENT_POWER`] when the current of `part` is far above its power over its
/// voltage.
fn current_power(part: &Part) -> Option<Vec<String>> {
    let (amperes, volts, watts) = (current(&part.current)?, lowest_voltage(&part.voltage)?, highest_power(&part.power)?);
    let draws = watts / volts;
    (amperes > CURRENT_FACTOR * draws).then(|| vec![part.current.trim().to_string(), format!("{draws:.1}")])
}

/// The numbers of `text` with the word after each (`20,4…28,8 V` → `(20.4, "")`, `(28.8, "V")`);
/// a comma is a decimal point.
fn values(text: &str) -> Vec<(f64, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && (chars[i].is_ascii_digit() || (matches!(chars[i], '.' | ',') && chars.get(i + 1).is_some_and(char::is_ascii_digit))) {
            i += 1;
        }
        let number: String = chars[start..i].iter().map(|c| if *c == ',' { '.' } else { *c }).collect();
        let mut j = i;
        while j < chars.len() && chars[j] == ' ' {
            j += 1;
        }
        let unit: String = chars[j..].iter().take_while(|c| c.is_alphabetic()).collect();
        if let Ok(value) = number.parse() {
            out.push((value, unit));
        }
    }
    out
}

/// The factor of the prefix of `unit` before `base` (`kW` of `W`: 1000); none when `unit` is
/// not `base` with a prefix.
fn scale(unit: &str, base: &str) -> Option<f64> {
    let prefix = unit.strip_suffix(base).or_else(|| unit.strip_suffix(&format!("{base}p")))?;
    match prefix {
        "" => Some(1.0),
        "m" => Some(1e-3),
        "µ" => Some(1e-6),
        "k" => Some(1e3),
        "M" => Some(1e6),
        _ => None,
    }
}

/// The first value of a current, in A.
fn current(text: &str) -> Option<f64> {
    let (value, unit) = values(text).into_iter().next()?;
    let unit = unit.strip_suffix("AC").or_else(|| unit.strip_suffix("DC")).filter(|u| !u.is_empty()).unwrap_or(&unit);
    Some(value * scale(unit, "A")?).filter(|a| *a > 0.0)
}

/// The lowest voltage, in V; a number without a unit counts as volts (`20,4…28,8 V`).
fn lowest_voltage(text: &str) -> Option<f64> {
    values(text).into_iter().filter(|(_, u)| u != "Hz").map(|(v, u)| v * scale(u.trim_end_matches("AC").trim_end_matches("DC"), "V").unwrap_or(1.0)).filter(|v| *v > 0.0).reduce(f64::min)
}

/// The highest power, in W or VA; none for an energy (`kWh`).
fn highest_power(text: &str) -> Option<f64> {
    if text.contains("Wh") {
        return None;
    }
    values(text).into_iter().filter_map(|(v, u)| Some(v * scale(&u, "W").or_else(|| scale(&u, "VA"))?)).filter(|w| *w > 0.0).reduce(f64::max)
}

/// What keeps `part` from being accepted, in English; empty if nothing does.
/// `manufacturers`: the names in use, for one spelling of each; `shared` as in [`check_parts`].
pub fn problems(part: &Part, manufacturers: &[String], shared: bool) -> Vec<String> {
    problems_with(part, manufacturers, shared, &BUILT_IN)
}

/// [`problems`] with the manufacturers of a parts database.
pub fn problems_with(part: &Part, manufacturers: &[String], shared: bool, makers: &Manufacturers) -> Vec<String> {
    let mut found: Vec<String> = texts(part, manufacturers, shared).into_iter().map(|(text, args)| fill(text, &args)).collect();
    // Shared catalogs refuse an incomplete or inconsistent part number; parts of one's own
    // are only warned about in [`check_parts`], so they can still be entered and saved.
    if shared {
        found.extend(consistency(part, true, makers).into_iter().map(|finding| finding.message));
    }
    found
}

/// Prefix, order-number and type-number findings of `part`. Shared catalogs refuse them;
/// parts of one's own get them as warnings so the part can still be entered and saved.
/// `makers`: the manufacturers of the parts database, whose short names are the prefixes.
pub fn consistency(part: &Part, shared: bool, makers: &Manufacturers) -> Vec<Finding> {
    let severity = if shared { Severity::Error } else { Severity::Warning };
    consistency_problems(part, makers).into_iter().map(|(text, args)| Finding::new(severity, "part", text, args)).collect()
}

/// [`problems`] as texts of [`TEXTS`] with their values.
fn texts(part: &Part, manufacturers: &[String], shared: bool) -> Vec<(&'static str, Vec<String>)> {
    let mut out = Vec::new();
    for (text, value) in [(MISSING_NUMBER, &part.number), (MISSING_DESCRIPTION, &part.description), (MISSING_MANUFACTURER, &part.manufacturer)] {
        // An accessory list (roadmap F13.4) is of no manufacturer.
        if value.trim().is_empty() && !(text == MISSING_MANUFACTURER && part.is_accessory_list()) {
            out.push((text, Vec::new()));
        }
    }
    if !part.number.trim().is_empty() {
        out.extend(number_problems(&part.number));
    }
    if shared && part.licence.trim().is_empty() {
        out.push((MISSING_LICENCE, Vec::new()));
    }
    if let Some(known) = other_spelling(&part.manufacturer, manufacturers) {
        out.push((SPELLING, vec![part.manufacturer.clone(), known.to_string()]));
    }
    let numbers = [(WIDTH, part.width, MAX_SIZE), (HEIGHT, part.height, MAX_SIZE), (DEPTH, part.depth, MAX_SIZE), (WEIGHT, part.weight, MAX_WEIGHT), (PRICE, part.price, f32::MAX)];
    let listed = part.prices.values().map(|p| (PRICE, p.price, f32::MAX));
    for (text, value, max) in numbers.into_iter().chain(listed) {
        if !(0.0..=max).contains(&value) {
            out.push((text, vec![value.to_string()]));
        }
    }
    for (text, value, units) in [(VOLTAGE_UNIT, &part.voltage, VOLTAGE), (CURRENT_UNIT, &part.current, CURRENT), (POWER_UNIT, &part.power, POWER)] {
        if value.chars().any(|c| c.is_ascii_digit()) && !names_unit(value, units) {
            out.push((text, vec![value.clone(), units[0].to_string()]));
        }
    }
    let sheet = part.datasheet.trim();
    if !sheet.is_empty() && !is_web_address(sheet) && !part.attachments.iter().any(|a| a.name == sheet) {
        out.push((DATASHEET, vec![sheet.to_string()]));
    }
    for link in &part.links {
        if let Some(archive) = link.archive() {
            if !crate::is_http_url(archive) {
                out.push((ARCHIVE, vec![archive.to_string()]));
            }
        }
    }
    out.extend(discrepancy_problems(part));
    out
}

/// Errors of the [`crate::Discrepancy`] list of `part`.
fn discrepancy_problems(part: &Part) -> Vec<(&'static str, Vec<String>)> {
    let mut out = Vec::new();
    if part.discrepancies.len() > crate::MAX_DISCREPANCIES {
        out.push((DISCREPANCY_MANY, vec![crate::MAX_DISCREPANCIES.to_string()]));
    }
    let mut seen = std::collections::BTreeSet::new();
    for d in &part.discrepancies {
        let field = d.field.trim();
        if field.is_empty() {
            out.push((DISCREPANCY_FIELD, Vec::new()));
        }
        if !field.is_empty() && d.field.chars().any(char::is_control) {
            out.push((DISCREPANCY_FIELD_CONTROL, vec![d.field.clone()]));
        }
        if !field.is_empty() && !crate::is_part_field(field) {
            out.push((DISCREPANCY_FIELD_UNKNOWN, vec![field.to_string()]));
        }
        if !field.is_empty() && !seen.insert(field.to_string()) {
            out.push((DISCREPANCY_FIELD_TWICE, vec![field.to_string()]));
        }
        if d.sources.is_empty() {
            out.push((DISCREPANCY_SOURCES, vec![field.to_string()]));
        }
        if d.sources.len() > crate::MAX_SOURCES {
            out.push((DISCREPANCY_SOURCES_MANY, vec![field.to_string(), crate::MAX_SOURCES.to_string()]));
        }
        for s in &d.sources {
            if s.value.trim().is_empty() {
                out.push((DISCREPANCY_VALUE, vec![field.to_string()]));
            } else if s.value.chars().any(char::is_control) {
                out.push((DISCREPANCY_VALUE_CONTROL, vec![field.to_string()]));
            }
            if s.source.chars().any(char::is_control) {
                out.push((DISCREPANCY_SOURCE_CONTROL, vec![field.to_string()]));
            }
            for url in [s.url.trim(), s.archive().unwrap_or("")] {
                if url.is_empty() {
                    continue;
                }
                if !crate::is_http_url(url) {
                    out.push((DISCREPANCY_URL, vec![url.to_string()]));
                } else if url.chars().count() > crate::MAX_LINK_LEN {
                    out.push((DISCREPANCY_URL_LEN, vec![crate::MAX_LINK_LEN.to_string()]));
                }
            }
        }
    }
    out
}

/// Warnings of the [`crate::Discrepancy`] list of `part`.
fn discrepancy_warnings(part: &Part) -> Vec<(&'static str, Vec<String>)> {
    let mut out = Vec::new();
    for d in &part.discrepancies {
        let field = d.field.trim();
        if d.reason.trim().is_empty() {
            out.push((DISCREPANCY_REASON, vec![field.to_string()]));
        }
        for s in &d.sources {
            let retrieved = s.retrieved.trim();
            if !retrieved.is_empty() && !crate::is_ymd(retrieved) {
                out.push((DISCREPANCY_DATE, vec![retrieved.to_string()]));
            }
        }
    }
    out
}

/// Prefix, order-number and type-number consistency of `part`, as texts of [`TEXTS`]. A known
/// manufacturer asks for its code before the first `.`; the order number and the type number
/// must both be filled in, and the part number is that prefix, a dot and the order number.
/// When a manufacturer has only one identifier, the type number duplicates the order number
/// (why: docs/features/parts.md).
fn consistency_problems(part: &Part, makers: &Manufacturers) -> Vec<(&'static str, Vec<String>)> {
    let mut out = Vec::new();
    let number = part.number.trim();
    // An accessory list (roadmap F13.4) has no order number.
    if number.is_empty() || part.is_accessory_list() {
        return out;
    }
    let code = makers.code(&part.manufacturer);
    if let (Some(code), Some((prefix, rest))) = (code, number.split_once('.')) {
        if !prefix.eq_ignore_ascii_case(code) {
            out.push((
                PREFIX_MISMATCH,
                vec![
                    number.to_string(),
                    prefix.to_string(),
                    code.to_string(),
                    part.manufacturer.trim().to_string(),
                    code.to_string(),
                    rest.to_string(),
                    prefix.to_string(),
                ],
            ));
        }
    }
    let prefix = code
        .map(str::to_string)
        .or_else(|| number.split_once('.').map(|(p, _)| p.to_string()))
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| part.manufacturer.trim().to_string());
    let order = part.order_number.trim();
    let type_number = part.type_number.trim();
    if order.is_empty() {
        out.push((MISSING_ORDER, vec![prefix.clone()]));
    } else {
        match number.split_once('.') {
            Some((_, rest)) if rest == order => {}
            Some((_, rest)) if !type_number.is_empty() && rest == type_number => {
                out.push((ORDER_TYPE, vec![number.to_string(), type_number.to_string(), order.to_string(), prefix.clone(), order.to_string()]));
            }
            Some((_, rest)) => {
                out.push((ORDER_MISMATCH, vec![number.to_string(), rest.to_string(), order.to_string(), prefix.clone(), order.to_string()]));
            }
            None if !type_number.is_empty() && number == type_number => {
                out.push((ORDER_NO_DOT_TYPE, vec![number.to_string(), type_number.to_string(), prefix.clone(), order.to_string()]));
            }
            None => {
                out.push((ORDER_NO_DOT, vec![number.to_string(), order.to_string(), prefix.clone(), order.to_string()]));
            }
        }
    }
    if type_number.is_empty() {
        if order.is_empty() {
            out.push((MISSING_TYPE_NO_ORDER, Vec::new()));
        } else {
            out.push((MISSING_TYPE, vec![order.to_string()]));
        }
    }
    out
}

/// Why `number` cannot be a part number, as texts of [`TEXTS`] with the number; empty when
/// it can. Manufacturer numbers may hold `/`, `\`, a leading or trailing `/`, `//` and
/// segments `.` or `..` (`PXC.0825670:/`, `PXC.SAC-4P-M12MS-M8FS SH BK/.../.`);
/// [`crate::part_file::stem`] writes those characters as `%XX` in the file name. A
/// control character and blanks at the ends are not allowed, nor dots alone: `..` as the
/// last part of an address means the folder above it, so no client could ask a server for
/// that part. An empty number is refused by [`problems`] as a missing number.
pub fn number_problems(number: &str) -> Vec<(&'static str, Vec<String>)> {
    let mut out = Vec::new();
    let arg = vec![number.to_string()];
    if number.trim() != number {
        out.push((BLANKS, arg.clone()));
    }
    if number.chars().any(char::is_control) {
        out.push((CONTROL, arg.clone()));
    }
    if !number.is_empty() && number.chars().all(|c| c == '.') {
        out.push((DOTS, arg));
    }
    out
}

/// The spelling of `name` the `known` names have, if it differs.
fn other_spelling<'a>(name: &str, known: &'a [String]) -> Option<&'a str> {
    let lower = name.trim().to_lowercase();
    if lower.is_empty() || known.iter().any(|k| k == name) {
        return None;
    }
    known.iter().find(|k| k.trim().to_lowercase() == lower).map(String::as_str)
}

/// Whether one of the words of `text` (`24 V DC`, `230V/400V`) is one of `units`.
fn names_unit(text: &str, units: &[&str]) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|word| units.contains(&word))
}

fn is_web_address(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

#[cfg(test)]
mod tests;
