//! Part variants (roadmap 2.22, plan `docs/roadmap/plans/2-22-part-references.md`, decision 8).
//!
//! The variants of a part are in its part file ([`PartRecord`]): each entry of the list `variants`
//! holds its ID, its part number and only the fields that differ. A field an entry names is the
//! variant's own, also when it is empty or zero (`null`: the default of the field); one it does not
//! name is the base's. In memory every variant is a whole part under its own number, with
//! [`Part::variant_of`] (the base) and [`Part::variant`] (the ID): no reader has to resolve it.
//! When the base changes, the fields a variant took from it follow ([`follow`]).
//!
//! A part with `variant_of` and no ID is the older form: a part of its own that takes every field it
//! leaves at its default from the base ([`resolve`]), so it cannot set one back to its default. It is
//! still read; [`adopt`] makes it a whole variant where its base is known. The one rule of the
//! project, the parts database and the quality gate of the part files.

use crate::Part;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::borrow::Cow;

/// The format the envelope of a part file with variants names; one without variants has 1. A
/// version that knows no variants in a file refuses 2 in a project folder instead of losing them.
pub const FILE_FORMAT: u32 = 2;
/// The fields a variant never takes from its base: absent in its entry they are at their default.
pub const OWN: &[&str] = &["revision", "modified", "portal_id", "variant_rule", "erp_number", "pdm_number"];
/// The fields that are files beside the part file of a parts folder; an entry names one only to say
/// that the variant has none (`null`).
pub const BESIDE: &[&str] = &["picture", "model_3d"];

/// The fields that go with the field `key`: a variant that names one of them has a value of its own
/// for `key` too, so that it never shows a translation or a list price of its base beside a
/// description or a price of its own.
pub fn follows(key: &str) -> &'static [&'static str] {
    match key {
        "descriptions" => &["description"],
        "notes" => &["note"],
        "prices" => &["price", "currency"],
        _ => &[],
    }
}

/// A part file as it is written: the part and its variants by their entries.
#[derive(Clone, Debug, Default)]
pub struct PartRecord {
    pub part: Part,
    pub entries: Vec<Map<String, Value>>,
    /// The fields of the part as the file holds them, for [`PartRecord::expand`]; empty without variants.
    item: Map<String, Value>,
}

impl PartRecord {
    /// The part file `bytes`: the library file of a part as a project folder writes it (an envelope
    /// of `kind` `part` with the part as its `item`), with the list `variants` beside the item when
    /// the part has some.
    pub fn read(bytes: &[u8]) -> Result<PartRecord, String> {
        #[derive(Deserialize)]
        struct File {
            #[serde(default)]
            format: u32,
            kind: String,
            item: Part,
            #[serde(default)]
            variants: Vec<Map<String, Value>>,
        }
        #[derive(Deserialize)]
        struct Item {
            item: Map<String, Value>,
        }
        let file: File = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if file.kind != "part" {
            return Err(format!("kind {}", file.kind));
        }
        if file.format > FILE_FORMAT {
            return Err(format!("format {}", file.format));
        }
        let item = if file.variants.is_empty() { Map::new() } else { serde_json::from_slice::<Item>(bytes).map_err(|e| e.to_string())?.item };
        Ok(PartRecord { part: file.item, entries: file.variants, item })
    }

    /// The variants of the part, each whole.
    pub fn variants(&self) -> Result<Vec<Part>, String> {
        self.entries.iter().map(|entry| self.expand(entry)).collect()
    }

    /// The variant of the entry `entry`, whole: the one place that puts one together.
    pub fn expand(&self, entry: &Map<String, Value>) -> Result<Part, String> {
        let mut fields = self.item.clone();
        for key in OWN.iter().copied().chain(["descriptions", "notes", "prices"].into_iter().filter(|k| follows(k).iter().any(|f| entry.contains_key(*f)))) {
            fields.remove(key);
        }
        for (key, value) in entry {
            match value {
                Value::Null => drop(fields.remove(key)),
                value => drop(fields.insert(key.clone(), value.clone())),
            }
        }
        let named = entry.get("number").and_then(Value::as_str).filter(|n| !n.is_empty()).ok_or("a variant without a part number")?;
        fields.insert("variant_of".into(), self.part.number.clone().into());
        let mut part: Part = serde_json::from_value(Value::Object(fields)).map_err(|e| format!("{named}: {e}"))?;
        if part.variant.is_empty() {
            part.variant = part.number.clone();
        }
        Ok(part)
    }
}

/// The parts of a part file, its variants whole after it ([`PartRecord`]); none when it holds none.
pub fn read_parts(bytes: &[u8]) -> Option<Vec<Part>> {
    let file = PartRecord::read(bytes).ok()?;
    let mut parts = vec![Part::default()];
    parts.extend(file.variants().ok()?);
    parts[0] = file.part;
    Some(parts)
}

/// The ID a variant `number` of `base` gets when it has none: what its number adds to the one of
/// the base (`2` of `SIE.3RT2015-V2`), else its number.
pub fn id_of(base: &str, number: &str) -> String {
    let rest = number.strip_prefix(base).unwrap_or_default().trim_start_matches(|c: char| !c.is_alphanumeric());
    let digits = rest.strip_prefix(['V', 'v']).filter(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()));
    match digits.unwrap_or(rest) {
        "" => number.to_string(),
        id => id.to_string(),
    }
}

/// The part `part` of the older form (`variant_of` without an ID) as a whole variant of the first
/// base of its chain that takes nothing from another part. None for another part, and when a base is
/// not known or the chain comes back to itself.
pub fn adopt<'a>(part: &'a Part, find: &dyn Fn(&str) -> Option<&'a Part>) -> Option<Part> {
    if !part.inherits() {
        return None;
    }
    let mut met = vec![part.number.as_str()];
    let mut root = find(&part.variant_of)?;
    while !root.variant_of.is_empty() {
        if met.contains(&root.number.as_str()) {
            return None;
        }
        met.push(&root.number);
        root = match find(&root.variant_of) {
            Some(base) => base,
            None if root.inherits() => return None,
            None => break,
        };
    }
    if met.contains(&root.number.as_str()) {
        return None;
    }
    let whole = resolve(part, find).into_owned();
    Some(Part { variant_of: root.number.clone(), variant: id_of(&root.number, &part.number), ..whole })
}

/// [`adopt`] for every part of `parts` whose base is among them.
pub fn adopt_all(parts: &mut [Part]) {
    if !parts.iter().any(Part::inherits) {
        return;
    }
    let whole: Vec<(usize, Part)> = {
        let by_number: std::collections::HashMap<&str, &Part> = parts.iter().rev().map(|p| (p.number.as_str(), p)).collect();
        parts.iter().enumerate().filter_map(|(i, p)| Some((i, adopt(p, &|n| by_number.get(n).copied())?))).collect()
    };
    for (i, part) in whole {
        parts[i] = part;
    }
}

/// The whole variant `variant` of the part `old` that became `new`: every field that is the one of
/// `old` takes the one of `new`, except those in `own` (the fields its entry names). The number, the
/// ID and the fields of [`OWN`] stay.
pub fn follow(old: &Part, new: &Part, variant: &Part, own: &dyn Fn(&str) -> bool) -> Part {
    // The models and pictures are compared and copied as they are, never through JSON.
    let bare = |p: &Part| Part { picture: String::new(), model_3d: None, ..p.clone() };
    let fields = |p: &Part| match serde_json::to_value(bare(p)) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    };
    let (before, after, mut mine) = (fields(old), fields(new), fields(variant));
    let was = mine.clone();
    let keys: std::collections::BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    for key in keys {
        let fixed = ["number", "variant_of", "variant"].contains(&key.as_str()) || OWN.contains(&key.as_str()) || own(key)
            || follows(key).iter().any(|f| own(f) || was.get(*f) != before.get(*f));
        if fixed || mine.get(key) != before.get(key) {
            continue;
        }
        match after.get(key) {
            Some(value) => drop(mine.insert(key.clone(), value.clone())),
            None => drop(mine.remove(key)),
        }
    }
    let Ok(mut out) = serde_json::from_value::<Part>(Value::Object(mine)) else { return variant.clone() };
    out.variant_of = new.number.clone();
    out.picture = if variant.picture == old.picture && !own("picture") { &new.picture } else { &variant.picture }.clone();
    out.model_3d = if variant.model_3d == old.model_3d && !own("model_3d") { &new.model_3d } else { &variant.model_3d }.clone();
    out
}

/// The part with the fields of its base filled in, the base resolved first along a chain of
/// variants. A part that is whole ([`Part::inherits`] is false), or whose base `find` does not know,
/// is returned as it is; a chain that comes back to a part met before ends there ([`cycle`] names it).
pub fn resolve<'a>(part: &'a Part, find: &dyn Fn(&str) -> Option<&'a Part>) -> Cow<'a, Part> {
    if !part.inherits() {
        return Cow::Borrowed(part);
    }
    let mut chain = vec![part];
    while let Some(base) = chain.last().filter(|p| p.inherits()).and_then(|p| find(&p.variant_of)) {
        if chain.iter().any(|p| p.number == base.number) {
            break;
        }
        chain.push(base);
    }
    let mut parts = chain.into_iter().rev();
    let Some(root) = parts.next() else { return Cow::Borrowed(part) };
    let mut out = Cow::Borrowed(root);
    for variant in parts {
        out = Cow::Owned(merge(&out, variant));
    }
    out
}

/// Puts part `number` into `parts` as it is stored, one that takes fields from a base
/// ([`Part::inherits`]) with its bases along the chain, each
/// from `find` where `parts` lacks it (a project's parts, a clipboard's). A chain that comes back to
/// a part met before ends there. A part added brings the shared accessory lists it refers to: without them
/// what it requires is not known (roadmap F13.4). Gives the numbers added.
pub fn push_with_bases(parts: &mut Vec<Part>, number: &str, find: &dyn Fn(&str) -> Option<Part>) -> Vec<String> {
    let (mut seen, mut added): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    let mut next = number.to_string();
    while !next.is_empty() && !seen.contains(&next) {
        let base = match parts.iter().find(|p| p.number == next) {
            Some(p) => base_of(p),
            None => {
                let Some(p) = find(&next) else { break };
                let base = base_of(&p);
                added.push(p.number.clone());
                let named: Vec<String> = p.accessories.iter().chain(&p.required_accessories).cloned().collect();
                parts.push(p);
                for n in named {
                    if !parts.iter().any(|q| q.number == n) {
                        if let Some(list) = find(&n).filter(Part::is_accessory_list) {
                            added.push(n);
                            parts.push(list);
                        }
                    }
                }
                base
            }
        };
        seen.push(std::mem::replace(&mut next, base));
    }
    added
}

/// Part `number` as new records (roadmap F13.5): the copy `to` first, then a copy of each of its `variants`, which belong
/// to `to`. A variant whose number begins with `number` begins with `to` instead, another gets `_COPY` behind it, counted
/// on while the number is `taken`. What names the one record in another system (revision, portal ID, ERP and PDM number)
/// stays with the source. None when `find` lacks one of the parts, or a part of `variants` is no variant of it.
pub fn copies(number: &str, to: &str, variants: &[String], find: &dyn Fn(&str) -> Option<Part>, taken: &dyn Fn(&str) -> bool) -> Option<Vec<Part>> {
    let record = |part: Part, number: String| Part { number, revision: 0, modified: 0, portal_id: String::new(), erp_number: String::new(), pdm_number: String::new(), ..part };
    let source = find(number)?;
    let mut base = record(source, to.to_string());
    if !base.variant.is_empty() {
        // Beside its source it is a further variant of the same base.
        base.variant = id_of(&base.variant_of, to);
    }
    let mut out = vec![base];
    for variant in variants {
        let part = find(variant).filter(|p| p.variant_of == number)?;
        let wished = variant.strip_prefix(number).filter(|rest| !rest.is_empty()).map_or_else(|| format!("{variant}_COPY"), |rest| format!("{to}{rest}"));
        let free = |n: &String| !taken(n) && out.iter().all(|p| p.number != *n);
        let new = std::iter::once(wished.clone()).chain((1..).map(|i| format!("{wished}_{i}"))).find(free)?;
        out.push(Part { variant_of: to.to_string(), ..record(part, new) });
    }
    Some(out)
}

/// The base a part takes fields from; empty for a whole part.
fn base_of(part: &Part) -> String {
    if part.inherits() { part.variant_of.clone() } else { String::new() }
}

/// The way a variant comes back to itself: the part numbers from `number` along `variant_of` to
/// the last before it again, none when the chain ends.
pub fn cycle<'a>(number: &str, find: &dyn Fn(&str) -> Option<&'a Part>) -> Option<Vec<String>> {
    let mut way = vec![number.to_string()];
    let mut at = find(number)?;
    while at.inherits() {
        if at.variant_of == number {
            return Some(way);
        }
        if way.contains(&at.variant_of) {
            return None;
        }
        way.push(at.variant_of.clone());
        at = find(&at.variant_of)?;
    }
    None
}

/// `own_part` with every field it leaves at its default taken from `base`. The number, the base, the
/// revision, the time of change and the portal id stay the variant's own.
pub fn merge(base: &Part, own_part: &Part) -> Part {
    let d = Part::default();
    fn pick<T: PartialEq + Clone>(own: &T, base: &T, default: &T) -> T {
        if own == default { base.clone() } else { own.clone() }
    }
    // No `..`: a new field of `Part` has to be given its rule here.
    let Part {
        number,
        type_number,
        order_number,
        manufacturer,
        supplier,
        description,
        note,
        descriptions,
        notes,
        top_group,
        group,
        subgroup,
        identifier,
        erp_number,
        pdm_number,
        price,
        currency,
        price_unit,
        prices,
        pack_quantity,
        quantity_unit,
        voltage,
        current,
        power,
        tech_data,
        certificates,
        datasheet,
        links,
        discrepancies,
        width,
        height,
        depth,
        weight,
        mounting,
        mounting_data,
        functions,
        symbol,
        plan_symbol,
        source_data,
        eplan_macro,
        eplan_variants,
        eplan_choices,
        symbols,
        native_macro,
        picture,
        accessories,
        required_accessories,
        accessory_list,
        accessory,
        accessory_mount,
        fits,
        components,
        model_2d,
        model_3d,
        photometry,
        connection_points,
        catalog,
        lifecycle,
        successor,
        variant_of,
        variant,
        variant_rule,
        attachments,
        revision,
        modified,
        portal_id,
        licence,
        drive_device_type,
        class,
    } = own_part;
    let mut out = Part {
        number: number.clone(),
        type_number: pick(type_number, &base.type_number, &d.type_number),
        order_number: pick(order_number, &base.order_number, &d.order_number),
        manufacturer: pick(manufacturer, &base.manufacturer, &d.manufacturer),
        supplier: pick(supplier, &base.supplier, &d.supplier),
        description: pick(description, &base.description, &d.description),
        note: pick(note, &base.note, &d.note),
        descriptions: if *description == d.description { pick(descriptions, &base.descriptions, &d.descriptions) } else { descriptions.clone() },
        notes: if *note == d.note { pick(notes, &base.notes, &d.notes) } else { notes.clone() },
        top_group: pick(top_group, &base.top_group, &d.top_group),
        group: pick(group, &base.group, &d.group),
        subgroup: pick(subgroup, &base.subgroup, &d.subgroup),
        identifier: pick(identifier, &base.identifier, &d.identifier),
        erp_number: erp_number.clone(),
        pdm_number: pdm_number.clone(),
        price: pick(price, &base.price, &d.price),
        currency: pick(currency, &base.currency, &d.currency),
        price_unit: pick(price_unit, &base.price_unit, &d.price_unit),
        prices: if (price, currency) == (&d.price, &d.currency) { pick(prices, &base.prices, &d.prices) } else { prices.clone() },
        pack_quantity: pick(pack_quantity, &base.pack_quantity, &d.pack_quantity),
        quantity_unit: pick(quantity_unit, &base.quantity_unit, &d.quantity_unit),
        voltage: pick(voltage, &base.voltage, &d.voltage),
        current: pick(current, &base.current, &d.current),
        power: pick(power, &base.power, &d.power),
        tech_data: pick(tech_data, &base.tech_data, &d.tech_data),
        certificates: pick(certificates, &base.certificates, &d.certificates),
        datasheet: pick(datasheet, &base.datasheet, &d.datasheet),
        links: pick(links, &base.links, &d.links),
        discrepancies: pick(discrepancies, &base.discrepancies, &d.discrepancies),
        width: pick(width, &base.width, &d.width),
        height: pick(height, &base.height, &d.height),
        depth: pick(depth, &base.depth, &d.depth),
        weight: pick(weight, &base.weight, &d.weight),
        mounting: pick(mounting, &base.mounting, &d.mounting),
        mounting_data: pick(mounting_data, &base.mounting_data, &d.mounting_data),
        functions: pick(functions, &base.functions, &d.functions),
        symbol: pick(symbol, &base.symbol, &d.symbol),
        plan_symbol: pick(plan_symbol, &base.plan_symbol, &d.plan_symbol),
        source_data: pick(source_data, &base.source_data, &d.source_data),
        eplan_macro: pick(eplan_macro, &base.eplan_macro, &d.eplan_macro),
        eplan_variants: pick(eplan_variants, &base.eplan_variants, &d.eplan_variants),
        eplan_choices: pick(eplan_choices, &base.eplan_choices, &d.eplan_choices),
        symbols: symbols.clone(),
        native_macro: pick(native_macro, &base.native_macro, &d.native_macro),
        picture: pick(picture, &base.picture, &d.picture),
        accessories: pick(accessories, &base.accessories, &d.accessories),
        required_accessories: pick(required_accessories, &base.required_accessories, &d.required_accessories),
        accessory_list: pick(accessory_list, &base.accessory_list, &d.accessory_list),
        accessory: pick(accessory, &base.accessory, &d.accessory),
        accessory_mount: pick(accessory_mount, &base.accessory_mount, &d.accessory_mount),
        fits: pick(fits, &base.fits, &d.fits),
        components: pick(components, &base.components, &d.components),
        model_2d: pick(model_2d, &base.model_2d, &d.model_2d),
        model_3d: pick(model_3d, &base.model_3d, &d.model_3d),
        photometry: pick(photometry, &base.photometry, &d.photometry),
        connection_points: pick(connection_points, &base.connection_points, &d.connection_points),
        catalog: pick(catalog, &base.catalog, &d.catalog),
        lifecycle: pick(lifecycle, &base.lifecycle, &d.lifecycle),
        successor: pick(successor, &base.successor, &d.successor),
        variant_of: variant_of.clone(),
        variant: variant.clone(),
        variant_rule: variant_rule.clone(),
        attachments: pick(attachments, &base.attachments, &d.attachments),
        revision: *revision,
        modified: *modified,
        portal_id: portal_id.clone(),
        licence: pick(licence, &base.licence, &d.licence),
        drive_device_type: pick(drive_device_type, &base.drive_device_type, &d.drive_device_type),
        class: pick(class, &base.class, &d.class),
    };
    // Those the variant took away of its base.
    out.drop_removed_eplan_variants();
    // The copies of the symbols it names, its own ones and those of its base.
    out.keep_symbol_copies(base);
    out
}

#[cfg(test)]
mod tests;
