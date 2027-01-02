//! BMEcat import (1.2 and 2005): the product catalogs manufacturers and wholesalers
//! publish, with ETIM / eCl@ss classification and features. Each product becomes a
//! part: identification, description, price, data sheet, the class and all features
//! as technical data; dimensions, weight, rated current / voltage and power loss go
//! into their fields where the feature names (or the ETIM codes) are known.

use crate::classes::{in_system, ClassTree, PartClass};
use crate::parts_import::{FeatureRule, PartsImportScheme};
use crate::xml::{self, Element};
use crate::{LinkKind, Part, PartLink, TopGroup};

/// UN/ECE unit codes used in catalogs and their symbols.
const UNITS: [(&str, &str); 14] = [
    ("MMT", "mm"),
    ("CMT", "cm"),
    ("MTR", "m"),
    ("GRM", "g"),
    ("KGM", "kg"),
    ("AMP", "A"),
    ("MAM", "mA"),
    ("VLT", "V"),
    ("WTT", "W"),
    ("KWT", "kW"),
    ("CEL", "°C"),
    ("HTZ", "Hz"),
    ("MMK", "mm²"),
    ("C62", ""),
];

fn unit_symbol(code: &str) -> &str {
    UNITS.iter().find(|u| u.0.eq_ignore_ascii_case(code)).map(|u| u.1).unwrap_or(code)
}

/// What a feature means for the part's own fields: by name (English / German) or by
/// its ETIM feature code.
#[derive(Clone, Copy, PartialEq)]
enum Meaning {
    Width,
    Height,
    Depth,
    Weight,
    Current,
    Voltage,
    PowerLoss,
    Other,
}

fn meaning(name: &str) -> Meaning {
    let n = name.trim().to_lowercase();
    match n.as_str() {
        "width" | "breite" | "ef000008" => Meaning::Width,
        "height" | "höhe" | "hoehe" | "ef000040" => Meaning::Height,
        "depth" | "tiefe" | "ef000049" => Meaning::Depth,
        "weight" | "gewicht" | "net weight" | "nettogewicht" => Meaning::Weight,
        _ if n.contains("power loss") || n.contains("verlustleistung") => Meaning::PowerLoss,
        _ if n.contains("rated current") || n.contains("rated operational current") || n.contains("bemessungsstrom") || n.contains("bemessungsbetriebsstrom") => Meaning::Current,
        _ if n.contains("rated voltage") || n.contains("control supply voltage") || n.contains("bemessungsspannung") || n.contains("steuerspeisespannung") => Meaning::Voltage,
        _ => Meaning::Other,
    }
}

fn number(v: &str) -> Option<f32> {
    v.trim().replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite())
}

/// A length in mm from a value and a unit symbol.
fn to_mm(v: f32, unit: &str) -> f32 {
    match unit {
        "cm" => v * 10.0,
        "m" => v * 1000.0,
        _ => v,
    }
}

/// Short manufacturer prefix for part numbers: `Phoenix Contact GmbH` → `PHOENIX`.
fn prefix(manufacturer: &str) -> String {
    manufacturer.split_whitespace().next().unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase()
}

/// The first child of `el` with one of the names (BMEcat 2005 / 1.2 spelling).
fn either<'a>(el: &'a Element, names: &[&str]) -> Option<&'a Element> {
    names.iter().find_map(|n| el.child(n))
}

fn text_either<'a>(el: &'a Element, names: &[&str]) -> &'a str {
    names.iter().map(|n| el.text_of(n)).find(|t| !t.is_empty()).unwrap_or("")
}

/// What the products of a catalog are read with.
struct Reading<'a> {
    supplier: &'a str,
    currency: &'a str,
    scheme: &'a PartsImportScheme,
    tree: Option<&'a ClassTree>,
    /// The class of every product, in place of its own.
    class: Option<&'a PartClass>,
}

impl Reading<'_> {
    /// The class of a product: of the system the scheme names, else its class for the products without one, else the
    /// first the product has. ECLASS comes before the others.
    fn class(&self, p: &Element) -> PartClass {
        if let Some(class) = self.class {
            return class.clone();
        }
        let has = features(p).map(|f| PartClass {
            system: f.text_of("REFERENCE_FEATURE_SYSTEM_NAME").to_string(),
            code: f.text_of("REFERENCE_FEATURE_GROUP_ID").to_string(),
            name: f.text_of("REFERENCE_FEATURE_GROUP_NAME").to_string(),
        });
        let has: Vec<PartClass> = has.filter(|c| !c.code.is_empty()).collect();
        let wanted = self.scheme.system.trim();
        let own = has.iter().find(|c| in_system(&c.system, if wanted.is_empty() { "ECLASS" } else { wanted }));
        let given = (!self.scheme.class.trim().is_empty()).then(|| PartClass { system: wanted.to_string(), code: self.scheme.class.trim().to_string(), name: String::new() });
        let class = own.cloned().or(given).or_else(|| has.first().cloned()).unwrap_or_default();
        match self.tree.and_then(|t| t.class(t.find(&class.code)?)) {
            Some(known) if class.name.is_empty() => PartClass { system: if class.system.is_empty() { known.system } else { class.system }, name: known.name, code: class.code },
            _ => class,
        }
    }
}

/// The feature groups of a product.
fn features<'a>(p: &'a Element) -> impl Iterator<Item = &'a Element> + 'a {
    p.all("PRODUCT_FEATURES").chain(p.all("ARTICLE_FEATURES"))
}

fn product(p: &Element, reading: &Reading) -> Option<Part> {
    let Reading { supplier, currency, scheme, .. } = *reading;
    let supplier_id = text_either(p, &["SUPPLIER_PID", "SUPPLIER_AID"]);
    let details = either(p, &["PRODUCT_DETAILS", "ARTICLE_DETAILS"]);
    let d = |names: &[&str]| details.map(|e| text_either(e, names)).unwrap_or("").to_string();
    let manufacturer = d(&["MANUFACTURER_NAME"]);
    let manufacturer_id = d(&["MANUFACTURER_PID", "MANUFACTURER_AID"]);
    let type_number = if manufacturer_id.is_empty() { d(&["MANUFACTURER_TYPE_DESCR"]) } else { manufacturer_id.clone() };
    let id = if type_number.is_empty() { supplier_id.to_string() } else { type_number.clone() };
    if id.is_empty() {
        return None;
    }
    let class = reading.class(p);
    let mut part = Part {
        number: scheme.part_number(&prefix(if manufacturer.is_empty() { supplier } else { &manufacturer }), &id, supplier_id, &class.code),
        class,
        type_number,
        order_number: supplier_id.to_string(),
        manufacturer,
        supplier: supplier.to_string(),
        description: d(&["DESCRIPTION_SHORT"]),
        note: d(&["DESCRIPTION_LONG"]),
        top_group: TopGroup::Electrical,
        currency: currency.to_string(),
        ..Default::default()
    };
    let mut tech: Vec<String> = Vec::new();
    // What the scheme says goes over what the names of the features mean.
    let mut ruled: Vec<(&FeatureRule, String, String, String)> = Vec::new();
    let ean = details.map(|e| {
        let mut v = Vec::new();
        e.descendants("INTERNATIONAL_PID", &mut v);
        v.first().map(|x| x.text.trim().to_string()).unwrap_or_else(|| e.text_of("EAN").to_string())
    });
    if let Some(ean) = ean.filter(|e| !e.is_empty()) {
        tech.push(format!("GTIN: {ean}"));
    }
    for f in features(p) {
        let system = f.text_of("REFERENCE_FEATURE_SYSTEM_NAME");
        let class = f.text_of("REFERENCE_FEATURE_GROUP_ID");
        let class_name = f.text_of("REFERENCE_FEATURE_GROUP_NAME");
        if !class.is_empty() {
            let kind = if system.to_uppercase().starts_with("ECLASS") || system.to_lowercase().starts_with("ecl@ss") { "eCl@ss class" } else { "ETIM class" };
            let named = if class_name.is_empty() { String::new() } else { format!(" {class_name}") };
            tech.push(format!("{kind}: {class}{named} ({system})"));
            if part.group.is_empty() && !class_name.is_empty() {
                part.group = class_name.to_string();
            }
        }
        for feat in f.all("FEATURE") {
            let code = feat.text_of("FNAME");
            let descr = feat.text_of("FDESCR");
            let values: Vec<&str> = feat.all("FVALUE").map(|v| v.text.trim()).filter(|v| !v.is_empty() && *v != "-").collect();
            if code.is_empty() || values.is_empty() {
                continue;
            }
            let unit = unit_symbol(feat.text_of("FUNIT")).to_string();
            let value = values.join(", ");
            let before = ruled.len();
            let called = if descr.is_empty() { code } else { descr };
            ruled.extend(scheme.rules(code, descr).map(|rule| (rule, called.to_string(), value.clone(), unit.clone())));
            if ruled.len() > before {
                continue;
            }
            let shown = if unit.is_empty() { value.clone() } else { format!("{value} {unit}") };
            let what = if meaning(code) != Meaning::Other { meaning(code) } else { meaning(descr) };
            let v = number(&value);
            match (what, v) {
                (Meaning::Width, Some(v)) => part.width = to_mm(v, &unit),
                (Meaning::Height, Some(v)) => part.height = to_mm(v, &unit),
                (Meaning::Depth, Some(v)) => part.depth = to_mm(v, &unit),
                (Meaning::Weight, Some(v)) => part.weight = if unit == "g" { v / 1000.0 } else { v },
                (Meaning::Current, _) if part.current.is_empty() => part.current = shown.clone(),
                (Meaning::Voltage, _) if part.voltage.is_empty() => part.voltage = shown.clone(),
                (Meaning::PowerLoss, Some(_)) => tech.push(format!("Power loss: {shown}")),
                _ => {}
            }
            let name = if descr.is_empty() { code.to_string() } else { format!("{descr} ({code})") };
            if !name.eq_ignore_ascii_case("Power loss") {
                tech.push(format!("{name}: {shown}"));
            }
        }
    }
    if let Some(order) = either(p, &["PRODUCT_ORDER_DETAILS", "ARTICLE_ORDER_DETAILS"]) {
        part.quantity_unit = order.text_of("ORDER_UNIT").to_string();
        part.pack_quantity = order.text_of("NO_CU_PER_OU").parse::<f32>().map(|v| v.max(1.0) as u32).unwrap_or(1);
        part.price_unit = order.text_of("PRICE_QUANTITY").parse::<f32>().map(|v| v.max(1.0) as u32).unwrap_or(1);
    }
    if let Some(prices) = either(p, &["PRODUCT_PRICE_DETAILS", "ARTICLE_PRICE_DETAILS"]) {
        let all: Vec<&Element> = prices.all("PRODUCT_PRICE").chain(prices.all("ARTICLE_PRICE")).collect();
        // Prefer the net list price.
        let price = all.iter().find(|x| x.attribute("price_type").is_some_and(|t| t.contains("net_list"))).or(all.first());
        if let Some(price) = price {
            part.price = number(price.text_of("PRICE_AMOUNT")).unwrap_or(0.0);
            let c = price.text_of("PRICE_CURRENCY");
            if !c.is_empty() {
                part.currency = c.to_string();
            }
        }
    }
    if let Some(mime) = p.child("MIME_INFO") {
        let docs: Vec<&Element> = mime.all("MIME").collect();
        let sheet = docs
            .iter()
            .find(|m| m.text_of("MIME_PURPOSE") == "data_sheet")
            .or_else(|| docs.iter().find(|m| m.text_of("MIME_TYPE") == "application/pdf"));
        if let Some(m) = sheet {
            part.datasheet = m.text_of("MIME_SOURCE").to_string();
        }
        for m in docs.iter().filter(|m| !sheet.is_some_and(|s| std::ptr::eq(*s, **m))) {
            if let Some(l) = mime_link(m) {
                part.add_link(l);
            }
        }
    }
    scheme.group_by_class(&mut part, reading.tree);
    // First, as the typed data (the power loss) takes the first line of a name.
    let mut lines: Vec<String> = ruled.iter().filter_map(|(rule, name, value, unit)| rule.put(&mut part, name, value, unit)).collect();
    lines.append(&mut tech);
    part.tech_data = lines.join("\n");
    Some(part)
}

/// A document of a product with a web address as a link; pictures are left out.
fn mime_link(m: &Element) -> Option<PartLink> {
    let url = m.text_of("MIME_SOURCE").trim();
    let purpose = m.text_of("MIME_PURPOSE").trim().to_ascii_lowercase();
    if !crate::api::is_web_link(url) || matches!(purpose.as_str(), "normal" | "thumbnail" | "detail" | "logo") {
        return None;
    }
    let title = m.text_of("MIME_DESCR").trim();
    let kind = if purpose == "data_sheet" { LinkKind::Datasheet } else { LinkKind::guess_named(url, title) };
    Some(PartLink::new(kind, url).titled(title))
}

/// Supplier ids of the products a product refers to as its accessories
/// (`accessories`) and as the products it is an accessory of (`base_product`).
type References = (Vec<String>, Vec<String>);

fn references(p: &Element) -> References {
    let (mut accessories, mut bases) = (Vec::new(), Vec::new());
    for r in p.all("PRODUCT_REFERENCE").chain(p.all("ARTICLE_REFERENCE")) {
        let to = text_either(r, &["PROD_ID_TO", "ART_ID_TO"]).trim().to_string();
        match r.attribute("type").unwrap_or_default() {
            _ if to.is_empty() => {}
            "accessories" => accessories.push(to),
            "base_product" => bases.push(to),
            _ => {}
        }
    }
    (accessories, bases)
}

/// Whether a text looks like a BMEcat document.
pub fn is_bmecat(text: &str) -> bool {
    let head: String = text.trim_start_matches('\u{feff}').trim_start().chars().take(2000).collect();
    head.starts_with('<') && head.contains("BMECAT")
}

/// Reads the products (BMEcat 2005) or articles (1.2) of a catalog as parts.
pub fn from_bmecat(text: &str) -> Result<Vec<Part>, String> {
    Ok(read(text, CatalogOptions::default())?.parts)
}

/// How [`read_catalog`] reads a catalog.
#[derive(Default)]
pub struct CatalogOptions<'a> {
    /// The scheme to read it with; else the one of `schemes` for its supplier, if there is one.
    pub scheme: Option<&'a PartsImportScheme>,
    pub schemes: &'a [PartsImportScheme],
    /// The code of the class every product gets, one of the tree if there is a tree; empty: the class of each product.
    pub class: &'a str,
    /// The classes to choose from, in place of those of the catalog.
    pub tree: Option<ClassTree>,
}

/// A catalog read.
#[derive(Debug)]
pub struct CatalogParts {
    pub parts: Vec<Part>,
    /// The name of the scheme it was read with; empty: none.
    pub scheme: String,
    pub tree: Option<ClassTree>,
    /// Why the classes the catalog brings along cannot be used.
    pub tree_error: Option<String>,
}

/// Reads a catalog with the import schemes, its parts as the parts database keeps them.
pub fn read_catalog(text: &str, options: CatalogOptions) -> Result<CatalogParts, String> {
    let mut catalog = read(text, options)?;
    for part in &mut catalog.parts {
        part.migrate_tech_data();
    }
    Ok(catalog)
}

fn read(text: &str, options: CatalogOptions) -> Result<CatalogParts, String> {
    let root = xml::parse(text)?;
    if root.name != "BMECAT" {
        return Err("not a BMEcat document".into());
    }
    let header = root.child("HEADER");
    let supplier = header.and_then(|h| h.child("SUPPLIER")).map(|s| text_either(s, &["SUPPLIER_NAME"])).unwrap_or("");
    let currency = header.and_then(|h| h.child("CATALOG")).map(|c| c.text_of("CURRENCY")).unwrap_or("");
    let none = PartsImportScheme::default();
    let scheme = options.scheme.or_else(|| PartsImportScheme::for_supplier(options.schemes, supplier)).unwrap_or(&none);
    let (tree, tree_error) = match options.tree {
        Some(tree) => (Some(tree), None),
        None => match ClassTree::from_catalog(&root, scheme.system.trim()) {
            Ok(tree) => (tree, None),
            Err(e) => (None, Some(e)),
        },
    };
    let class = match (options.class.trim(), &tree) {
        ("", _) => None,
        (code, Some(tree)) => Some(tree.find(code).and_then(|i| tree.class(i)).ok_or_else(|| format!("there is no class {code} in the tree"))?),
        (code, None) => Some(PartClass { system: scheme.system.trim().to_string(), code: code.to_string(), name: String::new() }),
    };
    let reading = Reading { supplier, currency, scheme, tree: tree.as_ref(), class: class.as_ref() };
    let parts = products(&root, &reading)?;
    if !scheme.number.trim().is_empty() || !scheme.prefix.trim().is_empty() {
        let mut seen = std::collections::HashSet::new();
        if let Some(p) = parts.iter().find(|p| !seen.insert(p.number.as_str())) {
            return Err(format!("the import scheme gives the part number {} to several products", p.number));
        }
    }
    Ok(CatalogParts { parts, scheme: scheme.name.clone(), tree, tree_error })
}

fn products(root: &Element, reading: &Reading) -> Result<Vec<Part>, String> {
    let mut products = Vec::new();
    root.descendants("PRODUCT", &mut products);
    root.descendants("ARTICLE", &mut products);
    let found: Vec<(Part, References)> = products.into_iter().filter_map(|p| Some((product(p, reading)?, references(p)))).collect();
    if found.is_empty() {
        return Err("the catalog has no products".into());
    }
    // References name supplier ids: the part number of a product of the catalog, else
    // the number such a product would get.
    let number_of = |id: &str| {
        found.iter().find(|(p, _)| p.order_number == id).map(|(p, _)| p.number.clone()).unwrap_or_else(|| reading.scheme.part_number(&prefix(reading.supplier), id, id, ""))
    };
    let resolved: Vec<References> = found.iter().map(|(_, (acc, bases))| (acc.iter().map(|id| number_of(id)).collect(), bases.iter().map(|id| number_of(id)).collect())).collect();
    Ok(found
        .into_iter()
        .zip(resolved)
        .map(|((mut part, _), (accessories, fits))| {
            part.accessories = accessories;
            part.accessory = !fits.is_empty();
            part.fits = fits;
            part
        })
        .collect())
}

#[cfg(test)]
mod tests;
