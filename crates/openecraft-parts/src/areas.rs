//! The data of a part by areas (roadmap F13.5): one or more areas of a part put on other parts, and parts compared
//! side by side. Every field of [`Part`] is in one area or in [`KEPT`]; the list does not compile without one of them.

use crate::Part;
use serde_json::Value;

/// A group of the data of a part that is copied as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Area {
    Texts,
    Classification,
    Purchasing,
    Technical,
    Documents,
    Mounting,
    /// The function templates with the connection points, and the symbols the templates name.
    Functions,
    Macros,
    Accessories,
    Components,
    Graphics,
    Lifecycle,
}

macro_rules! areas {
    ($($area:ident $code:literal [$($field:ident),*];)* => kept [$($kept:ident),*]) => {
        impl Area {
            pub const ALL: &'static [Area] = &[$(Area::$area),*];

            pub fn code(self) -> &'static str {
                match self { $(Area::$area => $code),* }
            }

            /// The fields of the area as the part file names them.
            pub fn fields(self) -> &'static [&'static str] {
                match self { $(Area::$area => &[$(stringify!($field)),*]),* }
            }

            fn same(self, a: &Part, b: &Part) -> bool {
                match self { $(Area::$area => [$(a.$field == b.$field),*].iter().all(|same| *same)),* }
            }

            fn copy(self, from: &Part, to: &mut Part) {
                match self { $(Area::$area => { $(to.$field.clone_from(&from.$field);)* })* }
            }
        }

        /// The fields that say which part it is, or belong to its record: no other part takes them.
        pub const KEPT: &[&str] = &[$(stringify!($kept)),*];

        const _: fn(&Part) = |part| {
            let Part { $($($field: _,)*)* $($kept: _),* } = part;
        };
    };
}

areas! {
    Texts "texts" [description, note, descriptions, notes];
    Classification "classification" [top_group, group, subgroup, class, identifier, drive_device_type];
    Purchasing "purchasing" [supplier, price, currency, price_unit, prices, pack_quantity, quantity_unit];
    Technical "technical" [voltage, current, power, tech_data, certificates];
    Documents "documents" [datasheet, links];
    Mounting "mounting" [width, height, depth, weight, mounting, mounting_data];
    Functions "functions" [functions, connection_points, symbol, symbols, eplan_variants, eplan_choices];
    Macros "macros" [plan_symbol, native_macro, eplan_macro];
    Accessories "accessories" [accessories, required_accessories, accessory, accessory_mount, fits];
    Components "components" [components];
    Graphics "graphics" [picture, model_2d, model_3d, photometry];
    Lifecycle "lifecycle" [lifecycle, successor];
    => kept [
        number, type_number, order_number, manufacturer, erp_number, pdm_number, catalog, licence, variant_of, variant, variant_rule,
        accessory_list, discrepancies, source_data, attachments, revision, modified, portal_id
    ]
}

impl Area {
    pub fn from_code(code: &str) -> Option<Area> {
        Area::ALL.iter().copied().find(|a| a.code().eq_ignore_ascii_case(code.trim()))
    }
}

/// Puts the `areas` of `from` on `to`, each as a whole: what `from` leaves empty is empty then. The areas that changed.
/// A reference of `from` to `to` is left out, as no part is its own accessory, component or successor, and claims
/// about a value that is replaced go with it.
pub fn paste(from: &Part, to: &mut Part, areas: &[Area]) -> Vec<Area> {
    let before = to.clone();
    for area in areas {
        area.copy(from, to);
    }
    let number = to.number.clone();
    for list in [&mut to.accessories, &mut to.required_accessories, &mut to.fits] {
        list.retain(|n| *n != number);
    }
    to.components.retain(|c| c.number != number);
    if to.successor == number {
        to.successor.clear();
    }
    let changed: Vec<Area> = Area::ALL.iter().copied().filter(|a| !a.same(&before, to)).collect();
    to.discrepancies.retain(|d| {
        let field = d.field.split('.').next().unwrap_or_default();
        !changed.iter().any(|a| a.fields().contains(&field))
    });
    changed
}

/// A line of a comparison: one value of every part.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// None: a field of [`KEPT`].
    pub area: Option<Area>,
    pub field: &'static str,
    /// The name of the value within `tech_data` (`Coil voltage`), else empty.
    pub key: String,
    /// In the order of the parts; `null` where a part has none.
    pub values: Vec<Value>,
    pub differs: bool,
}

/// Fields too large to read as values: a comparison says whether a part has them.
const LARGE: &[&str] = &["picture", "model_2d", "model_3d", "photometry", "symbols", "native_macro", "eplan_variants"];
/// Fields of the record, which say nothing about the part.
const RECORD: &[&str] = &["source_data", "revision", "modified", "portal_id"];

/// `parts` side by side: the number and what it is known by first, then area by area. Values no part has are left out,
/// technical data stand by their names.
pub fn compare(parts: &[&Part]) -> Vec<Row> {
    let light: Vec<Value> = parts.iter().map(|p| serde_json::to_value(without_large(p)).unwrap_or_default()).collect();
    let mut rows = Vec::new();
    let kept = KEPT.iter().filter(|f| !RECORD.contains(f)).map(|f| (None, *f));
    for (area, field) in kept.chain(Area::ALL.iter().flat_map(|a| a.fields().iter().map(|f| (Some(*a), *f)))) {
        if field == "tech_data" {
            rows.extend(technical_rows(parts, area));
            continue;
        }
        let (values, differs): (Vec<Value>, bool) = if LARGE.contains(&field) {
            (parts.iter().map(|p| if has_large(p, field) { Value::Bool(true) } else { Value::Null }).collect(), parts.windows(2).any(|w| !same_large(w[0], w[1], field)))
        } else {
            let values: Vec<Value> = light.iter().map(|p| p.get(field).filter(|v| !is_empty(v)).cloned().unwrap_or_default()).collect();
            let differs = values.windows(2).any(|w| w[0] != w[1]);
            (values, differs)
        };
        if values.iter().any(|v| !v.is_null()) {
            rows.push(Row { area, field, key: String::new(), values, differs });
        }
    }
    rows
}

fn is_empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::String(s) => s.trim().is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
    }
}

fn without_large(p: &Part) -> Part {
    Part { picture: String::new(), model_2d: None, model_3d: None, photometry: None, symbols: Vec::new(), native_macro: None, eplan_variants: Vec::new(), source_data: None, ..p.clone() }
}

fn has_large(p: &Part, field: &str) -> bool {
    match field {
        "picture" => !p.picture.is_empty(),
        "model_2d" => p.model_2d.is_some(),
        "model_3d" => p.model_3d.is_some(),
        "photometry" => p.photometry.is_some(),
        "symbols" => !p.symbols.is_empty(),
        "native_macro" => p.native_macro.is_some(),
        _ => !p.eplan_variants.is_empty(),
    }
}

fn same_large(a: &Part, b: &Part, field: &str) -> bool {
    match field {
        "picture" => a.picture == b.picture,
        "model_2d" => a.model_2d == b.model_2d,
        "model_3d" => a.model_3d == b.model_3d,
        "photometry" => a.photometry == b.photometry,
        "symbols" => a.symbols == b.symbols,
        "native_macro" => a.native_macro == b.native_macro,
        _ => a.eplan_variants == b.eplan_variants,
    }
}

/// The technical data by their names, in the order they come up; lines without a name are one row.
fn technical_rows(parts: &[&Part], area: Option<Area>) -> Vec<Row> {
    let read = |p: &Part| -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for line in p.tech_data.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (key, value) = line.split_once(':').map_or(("", line), |(k, v)| (k.trim(), v.trim()));
            match out.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
                Some((_, all)) => *all = format!("{all}\n{value}"),
                None => out.push((key.to_string(), value.to_string())),
            }
        }
        out
    };
    let data: Vec<Vec<(String, String)>> = parts.iter().map(|p| read(p)).collect();
    let mut keys: Vec<&str> = Vec::new();
    for (key, _) in data.iter().flatten() {
        if !keys.iter().any(|k| k.eq_ignore_ascii_case(key)) {
            keys.push(key);
        }
    }
    keys.iter().map(|key| {
        let values: Vec<Value> = data.iter().map(|d| d.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map_or(Value::Null, |(_, v)| Value::String(v.clone()))).collect();
        let differs = values.windows(2).any(|w| w[0] != w[1]);
        Row { area, field: "tech_data", key: key.to_string(), values, differs }
    }).collect()
}

#[cfg(test)]
mod tests;
