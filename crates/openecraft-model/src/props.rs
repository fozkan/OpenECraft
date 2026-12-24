//! Property placement: properties shown as texts beside a symbol, the position of
//! the tag block, and placement schemes – named arrangements of properties that are
//! applied to symbols and updated on all symbols using them.

use openecraft_i18n::{tr, tr_const, tr_fmt};
use crate::geom::{p, P};
use crate::model::*;
use crate::properties;
use crate::symlib::Symbols;
use std::sync::OnceLock;
pub use crate::model::{default_anchor, is_left, migrate};
pub use crate::model::props::Scheme;
pub mod layout;

/// Text of a placed property ("" if it has no value): the value in the unit, decimal
/// places and date format of the placement, with the property name in front and in
/// the languages the placement shows.
pub fn text(prj: &Project, page_i: usize, s: &SymbolInst, pp: &PlacedProp) -> String {
    let Some(d) = properties::valid_key(prj, &pp.key) else { return String::new() };
    // A property of several kinds is read from the first object the symbol has.
    let kinds = if d.kinds.is_empty() { std::slice::from_ref(&d.class) } else { &d.kinds[..] };
    let Some(obj) = kinds.iter().find_map(|c| properties::object_at_symbol(prj, page_i, s, *c)) else { return String::new() };
    let raw = properties::get(prj, &obj, &pp.key);
    let v = format_value(d, &raw, &pp.value);
    if v.is_empty() {
        return v;
    }
    let neutral = pp.format.languages == PropLanguages::Neutral;
    let name = (pp.name && !neutral).then(|| d.title_of(&pp.key));
    let with_name = |t: String| match &name {
        Some(n) => format!("{n}: {t}"),
        None => t,
    };
    let langs = &prj.languages;
    match &pp.format.languages {
        PropLanguages::Source => with_name(v),
        PropLanguages::Neutral => v,
        PropLanguages::One(code) => with_name(langs.translate(&v, code)),
        PropLanguages::Stacked | PropLanguages::SideBySide => {
            let mut shown: Vec<String> = Vec::new();
            for l in langs.all() {
                let t = with_name(langs.translate(&v, &l));
                if !shown.contains(&t) {
                    shown.push(t);
                }
            }
            shown.join(if pp.format.languages == PropLanguages::Stacked { "\n" } else { " / " })
        }
    }
}

/// A value as shown with the unit, decimal places, zero as blank and date format of a
/// placement (the property's own display where the placement sets none).
pub fn format_value(d: &properties::PropDef, raw: &str, f: &PropValueFormat) -> String {
    if raw.is_empty() {
        return String::new();
    }
    if *f == PropValueFormat::default() {
        return d.format(raw);
    }
    let number = |x: f64| match f.decimals {
        Some(n) => format!("{x:.*}", n as usize),
        None => crate::model::prop_value::shown(x),
    };
    let with_unit = |x: f64, unit: &str| {
        if f.blank_zero && x == 0.0 {
            String::new()
        } else if unit.is_empty() {
            number(x)
        } else {
            format!("{} {unit}", number(x))
        }
    };
    match d.parse_value(raw) {
        properties::PropValue::Quantity { si, group } if d.ty == properties::DataType::Quantity => {
            let unit = group.unit(&f.unit).or_else(|| group.unit(&d.unit)).unwrap_or(group.base());
            with_unit(unit.from_si(si), unit.display)
        }
        properties::PropValue::Int(n) if d.ty == properties::DataType::Integer => with_unit(n as f64, &d.unit),
        properties::PropValue::Real(x) if d.ty == properties::DataType::Real => with_unit(x, &d.unit),
        properties::PropValue::Date(t) | properties::PropValue::DateTime(t) => date_text(&t, f.date),
        _ => d.format(raw),
    }
}

/// `YYYY-MM-DD` with an optional `THH:MM` in the date format.
fn date_text(t: &str, format: DateFormat) -> String {
    let (date, time) = t.split_once('T').unwrap_or((t, ""));
    let parts: Vec<&str> = date.split('-').collect();
    let day = match (format, parts.as_slice()) {
        (DateFormat::Dmy, [y, m, d]) => format!("{d}.{m}.{y}"),
        (DateFormat::Mdy, [y, m, d]) => format!("{m}/{d}/{y}"),
        _ => date.to_string(),
    };
    if time.is_empty() { day } else { format!("{day} {time}") }
}

/// A symbol block resolves part data on its function's selected assignment.
pub fn function_property_text(prj: &Project, id: u64, key: &str) -> String {
    properties::display(prj, &properties::Object::Function(id), key)
}

/// Drawing and cable fields use their context; part fields retain function selection.
pub fn symbol_property_text(prj:&Project,page_i:usize,symbol:&SymbolInst,key:&str)->String {
    if let Some(definition)=properties::valid_key(prj,key)
        .filter(|d|matches!(d.class,properties::ObjectClass::Project|properties::ObjectClass::Page|properties::ObjectClass::Cable)) {
        return properties::object_at_symbol(prj,page_i,symbol,definition.class)
            .map(|object|properties::display(prj,&object,key)).unwrap_or_default();
    }
    function_property_text(prj,symbol.id,key)
}

/// Reference point of placed properties and schemes: right of and below the
/// symbol graphics, relative to the symbol position.
pub fn reference(symbols: &Symbols, s: &SymbolInst) -> P {
    symbols.get(&s.sym).map(|d| s.bounds(&d).max - s.pos + p(1.5, 2.0)).unwrap_or_default()
}

/// Adds a property text below the ones already placed.
pub fn add(symbols: &Symbols, s: &mut SymbolInst, key: &str) {
    let below = reference(symbols, s);
    let y = s.props.iter().map(|p| p.offset.y + 2.8).fold(below.y, f32::max);
    s.props.push(PlacedProp { key: key.into(), offset: p(below.x, y), ..Default::default() });
}

// ------------------------------------------------------------------- schemes

impl Scheme {
    pub fn title(&self) -> String {
        if self.builtin { tr_static(&self.name) } else { self.name.clone() }
    }
}

const BUILTIN: &[(&str, &[&str])] = &[
    (tr_const!("Description"), &["device.description"]),
    (tr_const!("Description and part"), &["device.description", "device.parts"]),
    (tr_const!("Part data"), &["device.parts", "device.type_numbers", "device.manufacturers"]),
    (tr_const!("Technical data"), &["device.rated_voltage", "device.rated_current", "device.rated_power"]),
    (tr_const!("Motor data"), &["device.rated_power", "device.rated_current", "device.speed"]),
    (tr_const!("Protection setting"), &["device.characteristic", "device.rated_current", "device.current_setting"]),
    (tr_const!("PLC data"), &["plc.symbolic", "plc.comment"]),
    (tr_const!("Terminal data"), &["terminal.description", "terminal.cross_section"]),
];

fn tr_static(name: &str) -> String {
    BUILTIN.iter().find(|b| b.0 == name).map(|b| tr(b.0).to_string()).unwrap_or_else(|| name.to_string())
}

/// The built-in schemes.
pub fn builtin_schemes() -> &'static [Scheme] {
    static SCHEMES: OnceLock<Vec<Scheme>> = OnceLock::new();
    SCHEMES.get_or_init(|| {
        BUILTIN
            .iter()
            .map(|(name, keys)| Scheme {
                name: name.to_string(),
                description: String::new(),
                entries: keys.iter().enumerate().map(|(i, k)| PlacedProp { key: k.to_string(), offset: p(0.0, i as f32 * 2.8), ..Default::default() }).collect(),
                builtin: true,
                ..Default::default()
            })
            .collect()
    })
}

pub fn builtin_scheme(name: &str) -> Option<&'static Scheme> {
    builtin_schemes().iter().find(|s| s.name == name)
}

/// The library kind of the schemes (`storage::library`).
pub const KIND: &str = "property_scheme";

/// The library ID of a scheme, which references hold: a built-in one has the ID
/// derived from its name, which no project scheme may take.
pub fn scheme_id(prj: &Project, s: &Scheme) -> String {
    if s.builtin { Project::derived_library_id(KIND, &s.name) } else { prj.library_id(KIND, &s.name) }
}

/// Whether the reference `r` names the scheme `s`, whose ID is `id`: by the ID, or by the
/// name an older file holds.
pub fn refers(r: &str, s: &Scheme, id: &str) -> bool {
    !r.is_empty() && (r == id || r == s.name)
}

/// A scheme by reference: its ID, or the name (of an older file, or typed); built-in or the
/// project's. An ID wins over a name.
pub fn scheme<'a>(prj: &'a Project, r: &str) -> Option<&'a Scheme> {
    if r.is_empty() {
        return None;
    }
    all_schemes(prj).find(|s| scheme_id(prj, s) == r).or_else(|| builtin_scheme(r)).or_else(|| prj.property_db.schemes.iter().find(|s| s.name == r))
}

impl Project {
    /// Number of symbols that were taken from each scheme, by the name of the scheme (a
    /// reference to no scheme by what it holds).
    pub fn scheme_usage(&self) -> std::collections::BTreeMap<String, usize> {
        let names = crate::props::names_by_id(self);
        let mut out = std::collections::BTreeMap::new();
        for s in self.pages.iter().flat_map(|pg| pg.symbols.iter()).filter(|s| !s.scheme.is_empty()) {
            let name = names.get(&s.scheme).map_or(s.scheme.as_str(), |n| n);
            *out.entry(name.to_string()).or_insert(0) += 1;
        }
        out
    }
}

/// The name of every scheme by its ID, to resolve many references at once.
pub fn names_by_id(prj: &Project) -> std::collections::HashMap<String, &str> {
    all_schemes(prj).map(|s| (scheme_id(prj, s), s.name.as_str())).collect()
}

pub fn all_schemes(prj: &Project) -> impl Iterator<Item = &Scheme> {
    builtin_schemes().iter().chain(prj.property_db.schemes.iter())
}

/// How far a scheme moves a text with the symbol: only what is measured from the
/// insertion point; a docked text moves with the one it is docked to, and the column
/// and row of the page path are the page's.
fn moved_by(pp: &PlacedProp, reference: P) -> P {
    if pp.position.dock.is_some() || pp.position.base != PropBase::Insertion {
        return P::default();
    }
    p(if pp.position.x_from_column { 0.0 } else { reference.x }, if pp.position.y_from_row { 0.0 } else { reference.y })
}

/// A scheme from the properties placed at a symbol.
pub fn capture(symbols: &Symbols, s: &SymbolInst, name: &str) -> Scheme {
    let r = reference(symbols, s);
    let entries = s.props.iter().map(|pp| PlacedProp { offset: pp.offset - moved_by(pp, r), local: false, ..pp.clone() }).collect();
    Scheme { name: name.trim().into(), entries, pin_labels: s.pin_text.clone(), contact_image: s.contact_text.clone(), ..Default::default() }
}

/// Places the properties of a scheme at a symbol (replacing the ones placed so far); the
/// symbol refers to it by its ID `id` ([`scheme_id`]).
pub fn apply_scheme(symbols: &Symbols, s: &mut SymbolInst, scheme: &Scheme, id: &str) {
    let r = reference(symbols, s);
    s.props = scheme.entries.iter().map(|e| placed(e, r)).collect();
    s.pin_text = scheme.pin_labels.clone();
    s.contact_text = scheme.contact_image.clone();
    s.scheme = id.into();
}

/// The entry `e` of a scheme placed at a symbol with the reference point `r`.
fn placed(e: &PlacedProp, r: P) -> PlacedProp {
    PlacedProp { offset: e.offset + moved_by(e, r), local: false, ..e.clone() }
}

/// Places a scheme again at a symbol that uses it ([`apply_scheme`]), keeping the texts changed
/// at the symbol (`local`): they take the place of the scheme's entries of their key.
pub fn place_again(symbols: &Symbols, s: &mut SymbolInst, scheme: &Scheme, id: &str) {
    let local: Vec<PlacedProp> = s.props.iter().filter(|pp| pp.local).cloned().collect();
    apply_scheme(symbols, s, scheme, id);
    let mut props: Vec<PlacedProp> = Vec::new();
    for pp in std::mem::take(&mut s.props) {
        if !local.iter().any(|l| l.key == pp.key) {
            props.push(pp);
        } else if !props.iter().any(|q| q.key == pp.key) {
            props.extend(local.iter().filter(|l| l.key == pp.key).cloned());
        }
    }
    let added: Vec<PlacedProp> = local.into_iter().filter(|l| !props.iter().any(|q| q.key == l.key)).collect();
    props.extend(added);
    s.props = props;
}

/// Takes the marks of the texts changed at a symbol (`local`) away: what is placed there is now what
/// its scheme places, or it has no scheme any more.
pub fn forget_changes(s: &mut SymbolInst) {
    s.props.iter_mut().for_each(|pp| pp.local = false);
}

/// Takes the scheme's entries of `key` again at a symbol in place of its texts of that key,
/// marks and all. False where the scheme does not place `key`.
pub fn reset_property(symbols: &Symbols, s: &mut SymbolInst, scheme: &Scheme, key: &str) -> bool {
    let r = reference(symbols, s);
    let from: Vec<PlacedProp> = scheme.entries.iter().filter(|e| e.key == key).map(|e| placed(e, r)).collect();
    if from.is_empty() {
        return false;
    }
    let at = s.props.iter().position(|pp| pp.key == key).unwrap_or(s.props.len());
    s.props.retain(|pp| pp.key != key);
    s.props.splice(at..at, from);
    true
}

/// Makes a scheme the default of a symbol variant (empty `scheme_name`: none).
pub fn set_default(prj: &mut Project, symbol: &str, scheme_name: &str) -> Result<(), String> {
    let symbol = crate::symlib::library_key(symbol.trim());
    if prj.symbol(symbol).is_none() {
        return Err(tr_fmt!("Unknown symbol: {}", symbol));
    }
    if scheme_name.is_empty() {
        prj.property_db.symbol_schemes.remove(symbol);
    } else {
        let id = scheme(prj, scheme_name).map(|s| scheme_id(prj, s)).ok_or_else(|| tr_fmt!("Unknown scheme: {}", scheme_name))?;
        prj.property_db.symbol_schemes.insert(symbol.into(), id);
    }
    Ok(())
}

/// The ID of the scheme the reference `r` (ID or name) names.
pub fn id_of(prj: &Project, r: &str) -> Option<String> {
    scheme(prj, r).map(|s| scheme_id(prj, s))
}

/// Every scheme by its ID, which references hold, with its title: the rows to pick one from.
pub fn choices(prj: &Project) -> Vec<(String, String)> {
    all_schemes(prj).map(|s| (scheme_id(prj, s), s.title())).collect()
}

/// The library of the project as its file holds it ([`crate::properties::Library::for_export`]): the
/// references to schemes by name, as the IDs of one project mean nothing in another.
pub fn library_for_export(prj: &Project) -> crate::properties::Library {
    let mut lib = prj.property_db.for_export();
    for r in lib.symbol_schemes.values_mut().chain(lib.functions.iter_mut().map(|d| &mut d.scheme)) {
        if let Some(s) = scheme(prj, r) {
            *r = s.name.clone();
        }
    }
    lib
}

/// The project's schemes that nothing uses: no symbol was taken from them and they
/// are no default of a symbol variant or function definition.
pub fn unused_schemes(prj: &Project) -> Vec<&Scheme> {
    prj.property_db.unused_schemes(&prj.scheme_usage(), &|name| prj.library_id(KIND, name))
}

/// Takes the settings of the placed property `from` (text height, horizontal alignment, text, format, text box, alignment
/// box, value and unit, name shown; not its place) into the entries of the scheme that
/// show the same property. Returns whether an entry changed.
pub fn take_settings(scheme: &mut Scheme, from: &PlacedProp) -> bool {
    let mut changed = false;
    for e in scheme.entries.iter_mut().filter(|e| e.key == from.key) {
        let before = e.clone();
        *e = PlacedProp {
            name: from.name,
            size: from.size,
            anchor: from.anchor,
            text: from.text.clone(),
            format: from.format.clone(),
            text_box: from.text_box.clone(),
            fit: from.fit.clone(),
            value: from.value.clone(),
            ..before.clone()
        };
        changed |= *e != before;
    }
    changed
}

/// Changes the schemes `names` (empty: all project schemes) with `edit`, which tells
/// whether it changed the scheme it got, and places every changed scheme again at the
/// symbols using it. All or none: nothing changes when `edit` or the check fails.
/// Returns the names of the schemes changed and the number of symbols updated.
pub fn edit_many(prj: &mut Project, names: &[String], mut edit: impl FnMut(&mut Scheme) -> Result<bool, String>) -> Result<(Vec<String>, usize), String> {
    for n in names {
        if builtin_scheme(n).is_some() {
            return Err(tr_fmt!("{} is a built-in scheme", n));
        }
        if !prj.property_db.schemes.iter().any(|s| &s.name == n) {
            return Err(tr_fmt!("Unknown scheme: {}", n));
        }
    }
    let mut changed = Vec::new();
    let mut edited = prj.property_db.schemes.clone();
    for s in edited.iter_mut().filter(|s| names.is_empty() || names.contains(&s.name)) {
        if edit(s)? {
            changed.push(s.name.clone());
        }
    }
    for s in edited.iter().filter(|s| changed.contains(&s.name)) {
        if let Some(e) = s.entries.iter().find(|e| properties::valid_key(prj, &e.key).is_none()) {
            return Err(tr_fmt!("Unknown property: {}", e.key));
        }
    }
    prj.property_db.schemes = edited;
    let symbols = changed.iter().map(|n| reapply(prj, n)).sum();
    Ok((changed, symbols))
}

/// Adds or replaces a project scheme.
pub fn define_scheme(prj: &mut Project, scheme: Scheme) -> Result<(), String> {
    if scheme.name.trim().is_empty() {
        return Err(tr("The scheme needs a name").into());
    }
    if builtin_scheme(&scheme.name).is_some() {
        return Err(tr_fmt!("{} is a built-in scheme", scheme.name));
    }
    if let Some(e) = scheme.entries.iter().find(|e| properties::valid_key(prj, &e.key).is_none()) {
        return Err(tr_fmt!("Unknown property: {}", e.key));
    }
    let scheme = Scheme { builtin: false, ..scheme };
    match prj.property_db.schemes.iter_mut().find(|s| s.name == scheme.name) {
        Some(s) => *s = scheme,
        None => prj.property_db.schemes.push(scheme),
    }
    claim_ids(prj);
    Ok(())
}

/// Gives the schemes added in this step their ID at once, so that the same step can refer to
/// them (`Project::follow_library_ids` would give them a new one after it): the ID derived from
/// the name, which another project derives alike, or a new one where a renamed scheme holds that.
pub fn claim_ids(prj: &mut Project) {
    let ids = prj.library_ids.entry(KIND.into()).or_default();
    for s in &prj.property_db.schemes {
        if !ids.contains_key(&s.name) {
            let derived = Project::derived_library_id(KIND, &s.name);
            let id = if ids.values().any(|v| *v == derived) { crate::uuid::v7() } else { derived };
            ids.insert(s.name.clone(), id);
        }
    }
}

/// Renames a project scheme. References by ID stay as they are; the ones by its old name
/// (of older files) take its ID, so that none is left behind.
pub fn rename_scheme(prj: &mut Project, name: &str, new_name: &str) -> Result<(), String> {
    let new_name = new_name.trim();
    let at = prj.property_db.schemes.iter().position(|s| s.name == name).ok_or_else(|| tr_fmt!("Unknown scheme: {}", name))?;
    if new_name.is_empty() {
        return Err(tr("The scheme needs a name").into());
    }
    if builtin_scheme(new_name).is_some() {
        return Err(tr_fmt!("{} is a built-in scheme", new_name));
    }
    if new_name == name {
        return Ok(());
    }
    if prj.property_db.schemes.iter().any(|s| s.name == new_name) {
        return Err(tr_fmt!("{} exists already", new_name));
    }
    let id = prj.library_id(KIND, name);
    let by_name = |r: &mut String| {
        if r == name {
            *r = id.clone();
        }
    };
    prj.property_db.symbol_schemes.values_mut().for_each(by_name);
    prj.property_db.functions.iter_mut().for_each(|d| by_name(&mut d.scheme));
    prj.each_symbol_mut(&mut |s| by_name(&mut s.scheme));
    prj.property_db.schemes[at].name = new_name.into();
    let ids = prj.library_ids.entry(KIND.into()).or_default();
    ids.remove(name);
    ids.insert(new_name.into(), id);
    Ok(())
}

/// Removes a project scheme; symbols using it keep their placed properties.
pub fn remove_scheme(prj: &mut Project, name: &str) {
    let Some(gone) = prj.property_db.schemes.iter().find(|s| s.name == name).cloned() else { return };
    let id = scheme_id(prj, &gone);
    let used = |r: &str| refers(r, &gone, &id);
    prj.property_db.schemes.retain(|s| s.name != name);
    prj.property_db.symbol_schemes.retain(|_, r| !used(r));
    prj.property_db.functions.iter_mut().filter(|d| used(&d.scheme)).for_each(|d| d.scheme.clear());
    prj.each_symbol_mut(&mut |s| {
        if used(&s.scheme) {
            s.scheme.clear();
            forget_changes(s);
        }
    });
    if let Some(ids) = prj.library_ids.get_mut(KIND) {
        ids.remove(name);
    }
}

/// Places the scheme `r` (ID or name) again at all symbols of editable pages that use
/// it, keeping their texts changed at the symbol ([`place_again`]). Returns the number of symbols updated.
pub fn reapply(prj: &mut Project, r: &str) -> usize {
    let symbols = prj.symbol_table();
    let Some(scheme) = scheme(prj, r).cloned() else { return 0 };
    let id = scheme_id(prj, &scheme);
    let mut n = 0;
    for pg in prj.pages.iter_mut().filter(|pg| pg.is_editable()) {
        for s in pg.symbols.iter_mut().filter(|s| refers(&s.scheme, &scheme, &id)) {
            place_again(&symbols, s, &scheme, &id);
            n += 1;
        }
    }
    n
}

/// Applies a scheme (ID or name) to symbols by id (on editable pages). Returns the number changed.
pub fn apply_to(prj: &mut Project, r: &str, ids: &[u64]) -> Result<usize, String> {
    let symbols = prj.symbol_table();
    let scheme = scheme(prj, r).cloned().ok_or_else(|| tr_fmt!("Unknown scheme: {}", r))?;
    let id = scheme_id(prj, &scheme);
    let mut n = 0;
    for pg in prj.pages.iter_mut().filter(|pg| pg.is_editable() && pg.symbols.iter().any(|s| ids.contains(&s.id))) {
        for s in pg.symbols.iter_mut().filter(|s| ids.contains(&s.id)) {
            apply_scheme(&symbols, s, &scheme, &id);
            n += 1;
        }
    }
    Ok(n)
}
