//! CSV / JSON import and export of parts.

use crate::{points_from_text, points_to_text, FnKind, FunctionTemplate, Manufacturers, Part, PartsDb, TopGroup, BUILT_IN};
use std::collections::BTreeMap;

const CSV_FIELDS: [&str; 33] = [
    "Part number",
    "Type number",
    "Order number",
    "Manufacturer",
    "Supplier",
    "Description",
    "Note",
    "Product top group",
    "Product group",
    "Product subgroup",
    "Identifier",
    "Price",
    "Currency",
    "Price unit",
    "Pack quantity",
    "Quantity unit",
    "Voltage",
    "Current",
    "Power",
    "Technical data",
    "Certificates",
    "Datasheet",
    "Width",
    "Height",
    "Depth",
    "Weight",
    "Mounting",
    "Functions",
    "Accessories",
    "Connection points",
    "Catalog",
    "Lifecycle",
    "Successor",
];

pub fn csv_escape(s: &str) -> String {
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// A list of part numbers in one cell: separated by commas, by ` | ` when a number has a comma
/// (`PXC.UT2,5-BU`; one such number alone is followed by ` |`).
fn numbers_to_text(numbers: &[String]) -> String {
    match numbers {
        [one] if one.contains(',') => format!("{one} |"),
        _ if numbers.iter().any(|n| n.contains(',')) => numbers.join(" | "),
        _ => numbers.join(","),
    }
}

/// The part numbers of a cell [`numbers_to_text`] wrote.
fn numbers_from_text(text: &str) -> Vec<String> {
    let separator = if text.contains('|') { '|' } else { ',' };
    text.split(separator).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// The texts per language or the prices per currency in one cell, as a JSON object; empty without any.
fn json_cell<T: serde::Serialize>(map: &BTreeMap<String, T>) -> String {
    if map.is_empty() { String::new() } else { serde_json::to_string(map).unwrap_or_default() }
}

/// The symbol keys of the functions of a part in their order as a JSON array, `*` before that of the
/// default function; empty when no function has one.
fn function_symbols_cell(functions: &[FunctionTemplate]) -> String {
    if functions.iter().all(|f| f.symbol.is_empty() && !f.default) {
        return String::new();
    }
    let keys: Vec<String> = functions.iter().map(|f| format!("{}{}", if f.default { "*" } else { "" }, f.symbol)).collect();
    serde_json::to_string(&keys).unwrap_or_default()
}

/// The port sizes of the functions of a part in their order as a JSON array; empty when no function has one.
fn function_sizes_cell(functions: &[FunctionTemplate]) -> String {
    if functions.iter().all(|f| f.sizes.is_empty()) {
        return String::new();
    }
    serde_json::to_string(&functions.iter().map(|f| f.sizes.as_str()).collect::<Vec<_>>()).unwrap_or_default()
}

/// The source discrepancies of a part in one cell, as a JSON array; empty without any.
fn discrepancies_cell(discrepancies: &[crate::Discrepancy]) -> String {
    if discrepancies.is_empty() { String::new() } else { serde_json::to_string(discrepancies).unwrap_or_default() }
}

/// The discrepancies of a CSV cell: empty without a cell, otherwise a JSON array.
fn discrepancies_from_text(number: &str, text: &str) -> Result<Vec<crate::Discrepancy>, String> {
    let text = text.trim();
    if text.is_empty() {
        Ok(Vec::new())
    } else {
        serde_json::from_str(text).map_err(|e| format!("discrepancies of '{number}': {e}"))
    }
}

pub fn to_csv(parts: &[Part]) -> String {
    let mut out = CSV_FIELDS.join(";");
    for key in crate::MOUNTING_KEYS {
        out.push(';');
        out.push_str(key);
    }
    out.push_str(";Components;Accessory;Accessory mounting;Fits;Links;Required accessories;Variant of;Variant;Archive links;Accessory list;Descriptions;Notes;Prices;Variant rule");
    // Written only when a part has one, so that a file without them stays as it was.
    let system_numbers = parts.iter().any(|p| !p.erp_number.is_empty() || !p.pdm_number.is_empty());
    if system_numbers {
        out.push_str(";ERP number;PDM number");
    }
    let classes = parts.iter().any(|p| !p.class.is_empty());
    if classes {
        out.push_str(";Class system;Class;Class name");
    }
    let function_symbols = parts.iter().any(|p| p.functions.iter().any(|f| f.default || !f.symbol.is_empty()));
    if function_symbols {
        out.push_str(";Function symbols");
    }
    let function_sizes = parts.iter().any(|p| p.functions.iter().any(|f| !f.sizes.is_empty()));
    if function_sizes {
        out.push_str(";Function sizes");
    }
    out.push_str(";Discrepancies");
    out.push('\n');
    for p in parts {
        let functions = p
            .functions
            .iter()
            // The description of a template (the channel it stands for) follows its pins after `~`.
            .map(|f| match f.description.trim() {
                "" => format!("{}:{}", f.kind.short(), f.pins),
                d => format!("{}:{}~{}", f.kind.short(), f.pins, d.replace(['|', '~'], " ")),
            })
            .collect::<Vec<_>>()
            .join("|");
        let top = match p.top_group {
            TopGroup::Electrical => "Electrical",
            TopGroup::Fluid => "Fluid",
            TopGroup::Mechanics => "Mechanics",
            TopGroup::Process => "Process",
        };
        let row = [
            p.number.clone(),
            p.type_number.clone(),
            p.order_number.clone(),
            p.manufacturer.clone(),
            p.supplier.clone(),
            p.description.clone(),
            p.note.clone(),
            top.to_string(),
            p.group.clone(),
            p.subgroup.clone(),
            p.identifier.clone(),
            format!("{:.2}", p.price),
            p.currency.clone(),
            p.price_unit.to_string(),
            p.pack_quantity.to_string(),
            p.quantity_unit.clone(),
            p.voltage.clone(),
            p.current.clone(),
            p.power.clone(),
            p.tech_data.clone(),
            p.certificates.clone(),
            p.datasheet.clone(),
            p.width.to_string(),
            p.height.to_string(),
            p.depth.to_string(),
            p.weight.to_string(),
            p.mounting.clone(),
            functions,
            numbers_to_text(&p.accessories),
            points_to_text(&p.connection_points),
            p.catalog.clone(),
            format!("{:?}", p.lifecycle),
            p.successor.clone(),
        ];
        let typed = crate::MOUNTING_KEYS.iter().map(|k| p.mounting_data.get(k).unwrap_or_default());
        let components = [crate::components_to_text(&p.components), if p.accessory { "yes".into() } else { String::new() }, if p.accessory_mount.is_auto() { String::new() } else { p.accessory_mount.key().into() }, numbers_to_text(&p.fits), crate::links_to_text(&p.links, " | "), numbers_to_text(&p.required_accessories), p.variant_of.clone(), p.variant.clone(), crate::archive_links_to_text(&p.links, " | "), p.accessory_list.key().into(), json_cell(&p.descriptions), json_cell(&p.notes), json_cell(&p.prices), p.variant_rule.clone()];
        let numbers = [&p.erp_number, &p.pdm_number].into_iter().filter(|_| system_numbers).cloned();
        let class = [&p.class.system, &p.class.code, &p.class.name].into_iter().filter(|_| classes).cloned();
        let symbols = function_symbols.then(|| function_symbols_cell(&p.functions));
        let sizes = function_sizes.then(|| function_sizes_cell(&p.functions));
        let discrepancies = [discrepancies_cell(&p.discrepancies)];
        out.push_str(&row.into_iter().chain(typed).chain(components).chain(numbers).chain(class).chain(symbols).chain(sizes).chain(discrepancies).map(|c| csv_escape(&c)).collect::<Vec<_>>().join(";"));
        out.push('\n');
    }
    out
}

/// Splits CSV text (separator `;` or `,`) into records, honouring quotes.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let sep = if text.lines().next().map(|l| l.contains(';')).unwrap_or(true) { ';' } else { ',' };
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                if row.iter().any(|c| !c.is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// Reads parts from CSV. Columns are matched by header name; unknown columns are ignored.
/// Lines starting with `#` before the header (the export information of the parts
/// server) are skipped.
pub fn from_csv(text: &str) -> Result<Vec<Part>, String> {
    let mut text = text.trim_start_matches('\u{feff}');
    while text.starts_with('#') {
        text = text.split_once('\n').map_or("", |(_, rest)| rest);
    }
    let rows = parse_csv(text);
    let Some((header, data)) = rows.split_first() else { return Err("empty file".into()) };
    let col = |name: &str| header.iter().position(|h| h.trim().eq_ignore_ascii_case(name));
    if col("Part number").is_none() {
        return Err("column 'Part number' missing".into());
    }
    let idx: Vec<Option<usize>> = CSV_FIELDS.iter().map(|f| col(f)).collect();
    let typed: Vec<(&str, usize)> = crate::MOUNTING_KEYS.iter().filter_map(|k| Some((*k, col(k)?))).collect();
    let components_col = col("Components");
    let accessory_cols = [col("Accessory"), col("Accessory mounting"), col("Fits")];
    let links_col = col("Links");
    let archive_links_col = col("Archive links");
    let list_col = col("Accessory list");
    let localized_cols = [col("Descriptions"), col("Notes"), col("Prices"), col("Variant rule")];
    let number_cols = [col("ERP number"), col("PDM number")];
    let class_cols = [col("Class system"), col("Class"), col("Class name")];
    let discrepancies_col = col("Discrepancies");
    let symbols_col = col("Function symbols");
    let sizes_col = col("Function sizes");
    let variant_cols = [col("Required accessories"), col("Variant of"), col("Variant")];
    let mut parts = Vec::new();
    for r in data {
        let get = |i: usize| idx[i].and_then(|c| r.get(c)).map(|s| s.trim().to_string()).unwrap_or_default();
        let num = |i: usize| get(i).replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite()).unwrap_or(0.0);
        let int = |i: usize, d: u32| get(i).parse::<u32>().unwrap_or(d);
        let number = get(0);
        if number.is_empty() {
            continue;
        }
        let top_group = match get(7).to_lowercase().as_str() {
            s if s.starts_with("fluid") => TopGroup::Fluid,
            s if s.starts_with("mech") => TopGroup::Mechanics,
            s if s.starts_with("proc") => TopGroup::Process,
            _ => TopGroup::Electrical,
        };
        let functions = get(27)
            .split('|')
            .filter(|s| !s.trim().is_empty())
            .filter_map(|s| {
                let (k, rest) = s.split_once(':').unwrap_or((s, ""));
                let (pins, description) = rest.split_once('~').unwrap_or((rest, ""));
                FnKind::from_short(k).map(|k| FunctionTemplate { description: description.trim().into(), ..FunctionTemplate::new(k, pins.trim()) })
            })
            .collect();
        parts.push(Part {
            number,
            type_number: get(1),
            order_number: get(2),
            manufacturer: get(3),
            supplier: get(4),
            description: get(5),
            note: get(6),
            top_group,
            group: get(8),
            subgroup: get(9),
            identifier: get(10),
            price: num(11),
            currency: if get(12).is_empty() { "EUR".into() } else { get(12) },
            price_unit: int(13, 1).max(1),
            pack_quantity: int(14, 1).max(1),
            quantity_unit: if get(15).is_empty() { "pcs".into() } else { get(15) },
            voltage: get(16),
            current: get(17),
            power: get(18),
            tech_data: get(19),
            certificates: get(20),
            datasheet: get(21),
            width: num(22),
            height: num(23),
            depth: num(24),
            weight: num(25),
            mounting: get(26),
            functions,
            accessories: numbers_from_text(&get(28)),
            // 2D / 3D models are only exchanged as JSON.
            model_2d: None,
            model_3d: None,
            photometry: None,
            connection_points: points_from_text(&get(29)),
            catalog: get(30),
            lifecycle: crate::portal::lifecycle_from_key(&get(31)).unwrap_or_default(),
            successor: get(32),
            ..Default::default()
        });
        if let Some(part) = parts.last_mut() {
            if let Some(c) = components_col {
                part.components = crate::components_from_text(r.get(c).map(|s| s.as_str()).unwrap_or_default());
            }
            part.accessory_list = crate::AccessoryList::from_key(list_col.and_then(|c| r.get(c)).map_or("", |s| s.as_str()));
            let [flag, mount, fits] = accessory_cols.map(|c| c.and_then(|c| r.get(c)).map(|s| s.trim()).unwrap_or_default());
            part.accessory = matches!(flag.to_ascii_lowercase().as_str(), "yes" | "true" | "1" | "x");
            part.accessory_mount = crate::AccessoryMount::from_key(mount).unwrap_or_default();
            let [links, archives] = [links_col, archive_links_col].map(|c| c.and_then(|c| r.get(c)).map(|s| s.as_str()).unwrap_or_default());
            let mut links = crate::links_from_text(links);
            crate::apply_archive_links(&mut links, archives);
            for l in links {
                // A link to the address of the datasheet field stays only for its archived copy ([`Part::all_links`]).
                let of_datasheet = l.archive().is_some() && l.url.trim() == part.datasheet.trim();
                if of_datasheet && !part.links.iter().any(|x| x.url.trim() == l.url.trim()) {
                    part.links.push(l);
                } else {
                    part.add_link(l);
                }
            }
            part.fits = numbers_from_text(fits);
            let [required, base, variant] = variant_cols.map(|c| c.and_then(|c| r.get(c)).map(|s| s.trim()).unwrap_or_default());
            part.variant_of = base.to_string();
            part.variant = if base.is_empty() { String::new() } else { variant.to_string() };
            let [descriptions, notes, prices, rule] = localized_cols.map(|c| c.and_then(|c| r.get(c)).map(|s| s.trim()).unwrap_or_default());
            part.descriptions = serde_json::from_str(descriptions).unwrap_or_default();
            part.notes = serde_json::from_str(notes).unwrap_or_default();
            part.prices = serde_json::from_str(prices).unwrap_or_default();
            part.variant_rule = rule.to_string();
            [part.erp_number, part.pdm_number] = number_cols.map(|c| c.and_then(|c| r.get(c)).map(|s| s.trim().to_string()).unwrap_or_default());
            let [system, code, name] = class_cols.map(|c| c.and_then(|c| r.get(c)).map(|s| s.trim().to_string()).unwrap_or_default());
            part.class = crate::classes::PartClass { system, code, name };
            let symbols: Vec<String> = symbols_col.and_then(|c| r.get(c)).and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
            for (f, s) in part.functions.iter_mut().zip(&symbols) {
                f.default = s.starts_with('*');
                f.symbol = s.trim_start_matches('*').to_string();
            }
            let sizes: Vec<String> = sizes_col.and_then(|c| r.get(c)).and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
            for (f, s) in part.functions.iter_mut().zip(sizes) {
                f.sizes = s;
            }
            if let Some(c) = discrepancies_col {
                part.discrepancies = discrepancies_from_text(&part.number, r.get(c).map(|s| s.as_str()).unwrap_or_default())?;
            }
            // A required accessory is an accessory too; a variant with no accessories of its own
            // takes them from its base, which has to list them.
            let inherits = part.inherits() && part.accessories.is_empty();
            for n in numbers_from_text(required) {
                if !inherits && !part.accessories.contains(&n) {
                    part.accessories.push(n.clone());
                }
                if !part.required_accessories.contains(&n) {
                    part.required_accessories.push(n);
                }
            }
            for (key, c) in &typed {
                let v = r.get(*c).map(|s| s.trim()).unwrap_or_default();
                if !v.is_empty() && !part.mounting_data.set(key, v) {
                    part.tech_data = [part.tech_data.as_str(), &format!("{key}: {v}")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
                }
            }
        }
    }
    Ok(parts)
}

/// Imports a parts file (JSON database / part list, BMEcat or CSV). Returns the parts.
pub fn import(text: &str) -> Result<Vec<Part>, String> {
    import_with(text, &BUILT_IN)
}

/// [`import`] with the manufacturers of the parts database the parts are for.
pub fn import_with(text: &str, makers: &Manufacturers) -> Result<Vec<Part>, String> {
    let mut parts = import_raw(text, makers)?;
    for p in &mut parts {
        p.migrate_tech_data();
    }
    Ok(parts)
}

fn import_raw(text: &str, makers: &Manufacturers) -> Result<Vec<Part>, String> {
    let t = text.trim_start_matches('\u{feff}').trim_start();
    if crate::bmecat::is_bmecat(t) {
        crate::bmecat::from_bmecat(t)
    } else if crate::eplan::is_eplan_xml(t) {
        crate::eplan::from_eplan_documents_with(&[t], makers)
    } else if t.starts_with('{') {
        serde_json::from_str::<PartsDb>(t).map(PartsDb::into_parts).map_err(|e| e.to_string())
    } else if t.starts_with('[') {
        serde_json::from_str::<Vec<Part>>(t).map_err(|e| e.to_string())
    } else {
        from_csv(t)
    }
}

#[cfg(test)]
mod tests;
