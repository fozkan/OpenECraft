//! The areas of the data of a part to choose from, and parts side by side ([`openecraft_parts::areas`], roadmap F13.5).

use crate::table::{Column, Table};
use openecraft_i18n::tr;
use openecraft_parts::areas::{compare, Area, Row};
use openecraft_parts::Part;
use serde_json::Value;
use std::collections::BTreeSet;

pub fn area_title(area: Area) -> &'static str {
    match area {
        Area::Texts => tr("Texts"),
        Area::Classification => tr("Classification"),
        Area::Purchasing => tr("Supplier, prices and packing"),
        Area::Technical => tr("Technical data"),
        Area::Documents => tr("Data sheet and links"),
        Area::Mounting => tr("Mounting data"),
        Area::Functions => tr("Functions and connection points"),
        Area::Macros => tr("Macros"),
        Area::Accessories => tr("Accessories"),
        Area::Components => tr("Components (assembly)"),
        Area::Graphics => tr("Picture and models"),
        Area::Lifecycle => tr("Lifecycle"),
    }
}

fn area_hint(area: Area) -> Option<&'static str> {
    Some(match area {
        Area::Technical => tr("Voltage, current, power, technical data and certificates"),
        Area::Mounting => tr("Dimensions, weight, clearances, holes and cutouts"),
        Area::Functions => tr("With the symbols the function templates name"),
        Area::Lifecycle => tr("Status and successor"),
        _ => return None,
    })
}

/// A checkbox for each area.
pub fn area_boxes(ui: &mut egui::Ui, chosen: &mut BTreeSet<Area>) {
    ui.horizontal_wrapped(|ui| {
        for area in Area::ALL {
            let mut on = chosen.contains(area);
            let response = ui.checkbox(&mut on, area_title(*area));
            if let Some(hint) = area_hint(*area) {
                response.on_hover_text(hint);
            }
            if on { chosen.insert(*area) } else { chosen.remove(area) };
        }
    });
}

/// The name of a field of a part, as the part editor has it.
pub fn field_title(field: &str) -> &str {
    match field {
        "number" => tr("Part number"),
        "type_number" => tr("Type number"),
        "order_number" => tr("Order number"),
        "manufacturer" => tr("Manufacturer"),
        "erp_number" => tr("ERP number"),
        "pdm_number" => tr("PDM number"),
        "catalog" => tr("Catalog"),
        "licence" => tr("Licence"),
        "variant_of" => tr("Variant of"),
        "variant" => tr("Variant ID"),
        "variant_rule" => tr("Variant rule"),
        "attachments" => tr("Files"),
        "discrepancies" => tr("Source discrepancies"),
        "description" => tr("Description"),
        "note" => tr("Note"),
        "descriptions" => tr("Description in further languages"),
        "notes" => tr("Note in further languages"),
        "top_group" => tr("Product top group"),
        "group" => tr("Product group"),
        "subgroup" => tr("Product subgroup"),
        "class" => tr("Class"),
        "identifier" => tr("Identifier"),
        "drive_device_type" => tr("Device type of the drive"),
        "supplier" => tr("Supplier"),
        "price" => tr("Price"),
        "currency" => tr("Currency"),
        "price_unit" => tr("Price unit"),
        "prices" => tr("Further prices"),
        "pack_quantity" => tr("Packaging quantity"),
        "quantity_unit" => tr("Quantity unit"),
        "voltage" => tr("Voltage"),
        "current" => tr("Current"),
        "power" => tr("Power"),
        "tech_data" => tr("Technical data"),
        "certificates" => tr("Certificates"),
        "datasheet" => tr("Datasheet (URL)"),
        "links" => tr("Links"),
        "width" => tr("Width"),
        "height" => tr("Height"),
        "depth" => tr("Depth"),
        "weight" => tr("Weight"),
        "mounting" => tr("Mounting"),
        "mounting_data" => tr("Mounting data"),
        "functions" => tr("Functions"),
        "connection_points" => tr("Connection points"),
        "symbol" => tr("Symbol"),
        "symbols" => tr("Symbols in the part"),
        "eplan_variants" => tr("Symbol variants"),
        "plan_symbol" => tr("Plan symbol"),
        "native_macro" => tr("Macro"),
        "accessories" => tr("Accessories"),
        "required_accessories" => tr("Required accessories"),
        "accessory" => tr("This part is an accessory"),
        "fits" => tr("Fits these parts"),
        "components" => tr("Components (assembly)"),
        "picture" => tr("Product picture"),
        "model_2d" => tr("2D front view"),
        "model_3d" => tr("3D model"),
        "photometry" => tr("Light distribution"),
        "lifecycle" => tr("Lifecycle"),
        "successor" => tr("Successor"),
        other => other,
    }
}

/// A value in one line: lists of names joined, of other things their number.
fn value_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(true) => tr("yes").into(),
        Value::Bool(false) => String::new(),
        // The numbers of a part are `f32`: 0.3, not 0.30000001192092896.
        Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), |f| (f as f32).to_string()),
        Value::String(s) => s.replace('\n', "; "),
        Value::Array(a) if a.iter().all(Value::is_string) => a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        Value::Array(a) => a.len().to_string(),
        Value::Object(o) => o.iter().map(|(k, v)| (k, value_text(v))).filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("; "),
    }
}

fn row_title(row: &Row) -> String {
    match row.key.is_empty() {
        true => field_title(row.field).to_string(),
        false => row.key.clone(),
    }
}

/// `parts` side by side as a table, a column for each; values that differ stand out. `only`: just those.
pub fn comparison(ui: &mut egui::Ui, key: &str, parts: &[&Part], only: &mut bool, max_height: f32) {
    ui.checkbox(only, tr("Only the values that differ"));
    // The numbers are the heads of the columns.
    let rows: Vec<Row> = compare(parts).into_iter().filter(|r| r.field != "number" && (r.differs || !*only)).collect();
    let mut columns = vec![Column::new("value", tr("Property")).min(140.0)];
    columns.extend(parts.iter().map(|p| Column::new(p.number.clone(), p.number.clone()).min(110.0)));
    let texts: Vec<Vec<String>> = rows.iter().map(|r| std::iter::once(row_title(r)).chain(r.values.iter().map(value_text)).collect()).collect();
    let mut table = Table::new(ui, key, &columns).max_height(max_height);
    if table.fit_all_requested() {
        table.fit_all_content(ui, |column| texts.iter().map(|t| t[column].as_str()).collect::<Vec<_>>());
    } else if let Some(column) = table.auto_size_column() {
        table.fit_content(ui, column, texts.iter().map(|t| t[column].as_str()));
    }
    let mut order: Vec<usize> = (0..rows.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|a, b| sort.compare(&texts[*a][sort.column], &texts[*b][sort.column]));
    }
    table.show(ui, order.len(), |_, _| {}, |_, mut row| {
        let at = order[row.index()];
        for (column, text) in texts[at].iter().enumerate() {
            row.col(|ui| {
                let shown = if column > 0 && rows[at].differs { egui::RichText::new(text).strong() } else { egui::RichText::new(text) };
                ui.label(shown).on_hover_text(text);
            });
        }
    });
}

#[cfg(test)]
mod tests;
