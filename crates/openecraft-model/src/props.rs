//! Property placement: properties shown as texts beside a symbol, the position of
//! the tag block, and placement schemes – named arrangements of properties that are
//! applied to symbols and updated on all symbols using them.

use openecraft_i18n::{tr, tr_const, tr_fmt};
use crate::geom::{p, P};
use crate::model::*;
use crate::properties;
use crate::symlib::Symbols;
use crate::translation::extent;
use std::sync::OnceLock;
pub use crate::model::{default_anchor, is_left, migrate};
pub use crate::model::props::Scheme;
pub mod layout;
pub mod parts;
mod settle;
pub use settle::settle_choices;

/// The definition of a property placed at a symbol and the object it is read from.
fn object_of<'a>(prj: &'a Project, page_i: usize, s: &SymbolInst, key: &str) -> Option<(&'a properties::PropDef, properties::Object)> {
    let d = properties::valid_key(prj, key)?;
    // A property of several kinds is read from the first object the symbol has.
    let kinds = if d.kinds.is_empty() { std::slice::from_ref(&d.class) } else { &d.kinds[..] };
    Some((d, kinds.iter().find_map(|c| properties::object_at_symbol(prj, page_i, s, *c))?))
}

/// Text of a placed property ("" if it has no value): the value in the unit, decimal
/// places and date format of the placement, with the property name in front and in
/// the languages the placement shows.
pub fn text(prj: &Project, page_i: usize, s: &SymbolInst, pp: &PlacedProp) -> String {
    let Some((d, obj)) = object_of(prj, page_i, s, &pp.key) else { return String::new() };
    let _page = properties::seen_from(prj, page_i);
    let raw = properties::get(prj, &obj, &pp.key);
    let v = format_value(d, &raw, &pp.value);
    // A part can have a text in another language alone.
    if v.is_empty() && !d.is_part_text() {
        return v;
    }
    let langs = &prj.languages;
    let name = pp.name.then(|| d.title_of(&pp.key));
    let with_name = |t: String| match &name {
        // Beside a text in the display languages the name is in the language of each.
        Some(_) if !langs.display.is_empty() => format!("{}: {t}", d.title_of(&pp.key)),
        Some(n) => format!("{n}: {t}"),
        None => t,
    };
    match &pp.format.languages {
        PropLanguages::Neutral => v,
        PropLanguages::Source if !d.is_project_text() => with_name(v),
        which if d.is_part_text() => langs.compose(which, &|_| match format_value(d, &properties::get(prj, &obj, &pp.key), &pp.value) {
            t if t.is_empty() => t,
            t => with_name(t),
        }),
        which => {
            let off = switched_off(prj, d, &obj);
            langs.compose(which, &|l| with_name(if off { v.clone() } else { langs.translate(&v, l) }))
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
            let x = unit.from_si(si);
            // The gauge 0 is a conductor of 1/0 AWG.
            let zero = if unit.symbol == "AWG" { si == 0.0 } else { x == 0.0 };
            if f.blank_zero && zero { String::new() } else { unit.written(&number(x)) }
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

/// [`text`] with its parts.
pub fn shown(prj: &Project, page_i: usize, s: &SymbolInst, pp: &PlacedProp) -> parts::Shown {
    let _page = properties::seen_from(prj, page_i);
    let text = text(prj, page_i, s, pp);
    let parts = object_of(prj, page_i, s, &pp.key).and_then(|(_, obj)| parts::of(prj, &obj, &pp.key, &text));
    parts::Shown { text, parts, ..Default::default() }
}

/// Drawing and cable fields use their context; part fields retain function selection.
pub fn symbol_property_text(prj: &Project, page_i: usize, symbol: &SymbolInst, key: &str) -> String {
    symbol_property_shown(prj, page_i, symbol, key).text
}

/// Whether the value of `d` of `object`, a text of the project, is of a kind or on a page that is not translated.
fn switched_off(prj: &Project, d: &properties::PropDef, object: &properties::Object) -> bool {
    use properties::Object;
    let langs = &prj.languages;
    if langs.skip_texts.is_empty() && langs.skip_pages.is_empty() {
        return false;
    }
    let (holder, page) = match object {
        Object::Project => ("project", None),
        Object::Page(id) => ("page", prj.pages.iter().find(|pg| pg.id == *id)),
        Object::Device(_) => ("device", None),
        Object::Function(id) => ("symbol", extent::page_of(prj, *id)),
        Object::Cable(_) => ("cable", None),
        _ => return false,
    };
    match d.key.as_str() {
        _ if d.translate => extent::skips(prj, &format!("{holder}.{}", d.key), page),
        extent::PROJECT_DESCRIPTION | extent::PAGE_DESCRIPTION | extent::DEVICE_DESCRIPTION | extent::CABLE_DESCRIPTION => extent::skips(prj, &d.key, page),
        // The function text and what is made of it.
        _ => extent::skips(prj, extent::FUNCTION_TEXT, page),
    }
}

/// The value `text` of the property `key` of `object` as the pages show it: a project text in the display languages.
pub fn in_languages(prj: &Project, object: &properties::Object, key: &str, text: String) -> String {
    match properties::valid_key(prj, key) {
        Some(d) if d.is_project_text() && !switched_off(prj, d, object) => prj.languages.shown(&text),
        _ => text,
    }
}

/// The property `key` of `object` as the pages show it, in the display languages.
pub fn object_text(prj: &Project, object: &properties::Object, key: &str) -> String {
    if properties::valid_key(prj, key).is_some_and(|d| d.is_part_text()) {
        prj.languages.compose(&PropLanguages::Source, &|_| properties::display(prj, object, key))
    } else {
        in_languages(prj, object, key, properties::display(prj, object, key))
    }
}

/// [`symbol_property_text`] with its parts and where their links lead.
pub fn symbol_property_shown(prj: &Project, page_i: usize, symbol: &SymbolInst, key: &str) -> parts::Shown {
    use properties::ObjectClass::{Cable, Page, Project};
    let _page = properties::seen_from(prj, page_i);
    let object = match properties::valid_key(prj, key).filter(|d| d.is_list() || matches!(d.class, Project | Page | Cable)) {
        // A list counts from the object it is defined for: the connection points of a device are not those of a symbol.
        Some(d) if d.is_list() => object_of(prj, page_i, symbol, key).map(|(_, o)| o),
        Some(definition) => properties::object_at_symbol(prj, page_i, symbol, definition.class),
        None => Some(properties::Object::Function(symbol.id)),
    };
    let Some(object) = object else { return parts::Shown::default() };
    let text = object_text(prj, &object, key);
    let parts = parts::of(prj, &object, key, &text);
    let targets = parts.as_ref().map(|r| parts::targets(prj, r)).unwrap_or_default();
    parts::Shown { text, parts, targets }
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

/// Between the columns of the parts of a list ([`place_list`]).
const LIST_GAP: f32 = 4.0;

/// The lists a symbol can show ([`properties::PropDef::is_list`]).
pub fn lists_at<'a>(prj: &'a Project, page_i: usize, s: &SymbolInst) -> Vec<&'a properties::PropDef> {
    let at = |d: &properties::PropDef| if d.kinds.is_empty() { vec![d.class] } else { d.kinds.clone() }.into_iter().any(|c| properties::object_at_symbol(prj, page_i, s, c).is_some());
    prj.property_db.properties.iter().filter(|d| d.is_list() && !d.deprecated && at(d)).collect()
}

/// Places the texts of every entry a list has at the symbol: an entry `distance` below the
/// one before, its `parts` (all without any) side by side, each column as wide as its widest
/// text. A text that is placed already stays where it is, and those added join its row and
/// its column. Returns the number of texts added.
pub fn place_list(prj: &Project, page_i: usize, s: &mut SymbolInst, key: &str, parts: &[String], distance: f32) -> Result<usize, String> {
    use crate::block_format::lists;
    let d = properties::def(prj, key).filter(|d| d.key == key).ok_or_else(|| tr_fmt!("Unknown property: {}", key))?;
    let list = lists::list_of(d).ok_or_else(|| tr_fmt!("{} is no list", key))?;
    if let Some(bad) = parts.iter().find(|p| list.part(p).is_none()) {
        return Err(tr_fmt!("The list {} has no part {}", key, bad));
    }
    let kinds = if d.kinds.is_empty() { std::slice::from_ref(&d.class) } else { &d.kinds[..] };
    let obj = kinds.iter().find_map(|c| properties::object_at_symbol(prj, page_i, s, *c)).ok_or_else(|| tr_fmt!("{} is not a property of this symbol", d.title()))?;
    let _kept = lists::keep(prj);
    let entries = lists::entries(prj, &obj, d)?;
    let below = reference(&prj.symbol_table(), s);
    let start = s.props.iter().map(|p| p.offset.y + 2.8).fold(below.y, f32::max);
    let key_of = |at: &[crate::format_lang::At], part: &str| format!("{key}{}", crate::format_lang::entry_text(at, part));
    let placed: std::collections::HashMap<String, PlacedProp> = s.props.iter().filter(|q| q.key.strip_prefix(key).is_some_and(|entry| entry.starts_with('['))).map(|q| (q.key.clone(), q.clone())).collect();
    // The rows and columns that are there already, and the right end of the columns. The offset
    // of a docked text, or of one with another base, is no place in them.
    let in_grid = |at: &[crate::format_lang::At], part: &str| placed.get(&key_of(at, part)).filter(|q| q.position == Default::default()).map(|q| q.offset);
    let known: Vec<Option<f32>> = entries.iter().map(|at| list.parts.iter().find_map(|(part, _)| in_grid(at, part).map(|o| o.y))).collect();
    let mut x = below.x;
    for q in placed.values().filter(|q| q.position == Default::default()) {
        let width = text(prj, page_i, s, q).lines().map(|l| crate::text::drawn_width(l, q.size, false)).fold(0.0, f32::max);
        x = x.max(q.offset.x + width + LIST_GAP);
    }
    let rows = list_rows(&known, start, distance);
    let mut added = 0;
    for (part, _) in list.parts.iter().filter(|(p, _)| parts.is_empty() || parts.contains(p)) {
        let column = entries.iter().find_map(|at| in_grid(at, part)).map(|o| o.x);
        let mut width = 0.0f32;
        for (at, y) in entries.iter().zip(&rows) {
            let pp = PlacedProp { key: key_of(at, part), offset: p(column.unwrap_or(x), *y), ..Default::default() };
            if placed.contains_key(&pp.key) {
                continue;
            }
            width = text(prj, page_i, s, &pp).lines().map(|l| crate::text::drawn_width(l, pp.size, false)).fold(width, f32::max);
            s.props.push(pp);
            added += 1;
        }
        if column.is_none() {
            x += width + LIST_GAP;
        }
    }
    Ok(added)
}

/// The heights of the rows of a list: those `known` as they are, any other `distance` below the
/// one before it, or below all of them where another row is in that place.
fn list_rows(known: &[Option<f32>], start: f32, distance: f32) -> Vec<f32> {
    let Some((first, at)) = known.iter().enumerate().find_map(|(i, y)| Some((i, (*y)?))) else {
        return (0..known.len()).map(|i| start + distance * i as f32).collect();
    };
    let mut taken: Vec<f32> = known.iter().flatten().copied().collect();
    let mut lowest = taken.iter().copied().fold(at, f32::max);
    let mut before = at - distance * (first + 1) as f32;
    let mut rows = Vec::with_capacity(known.len());
    for y in known {
        let row = y.unwrap_or_else(|| {
            let next = before + distance;
            let free = !taken.iter().any(|t| (t - next).abs() < distance * 0.5);
            let row = if free { next } else { lowest + distance };
            taken.push(row);
            row
        });
        lowest = lowest.max(row);
        before = row;
        rows.push(row);
    }
    rows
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
    if s.builtin { Project::derived_library_id(KIND, &s.name) } else { prj.id_of_key(KIND, &s.name).unwrap_or_else(|| prj.library_id(KIND, &s.name)) }
}

/// Whether the reference `r` names the scheme `s`, whose ID is `id`: by the ID, or by the
/// name an older file holds.
pub fn refers(r: &str, s: &Scheme, id: &str) -> bool {
    !r.is_empty() && (r == id || r == s.name)
}

/// A scheme by reference: its ID, or the name (of an older file, or typed); built-in or from the standard its name
/// resolves from. An ID wins over a name, and a built-in scheme over one of a standard with its name.
pub fn scheme<'a>(prj: &'a Project, r: &str) -> Option<&'a Scheme> {
    if r.is_empty() {
        return None;
    }
    let named = |name: &str| builtin_scheme(name).or_else(|| prj.resolve_with(KIND, name, |s| s.property_scheme.iter().find(|x| x.name == name)));
    let builtin = builtin_schemes().iter().find(|s| scheme_id(prj, s) == r);
    builtin.or_else(|| prj.key_of_id(KIND, r).and_then(|name| named(&name))).or_else(|| named(r))
}

impl Project {
    /// Like [`Project::scheme_usage`], with the symbols of options that are switched off.
    pub fn scheme_usage_everywhere(&self) -> std::collections::BTreeMap<String, usize> {
        self.whole_project().scheme_usage()
    }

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

/// The name of every scheme by its ID, to resolve many references at once; one two standards have has the ID of each.
pub fn names_by_id(prj: &Project) -> std::collections::HashMap<String, &str> {
    let others = prj.standards.libraries.iter().flat_map(|(standard, l)| l.property_scheme.iter().map(move |s| (prj.standard_library_id(standard, KIND, &s.name), s.name.as_str())));
    others.chain(all_schemes(prj).map(|s| (scheme_id(prj, s), s.name.as_str()))).collect()
}

/// The built-in schemes, then those of the project's standards, each once, as its name resolves.
pub fn all_schemes(prj: &Project) -> impl Iterator<Item = &Scheme> {
    let own = prj.resolved_items(KIND, |s| s.property_scheme.as_slice());
    builtin_schemes().iter().chain(own.into_iter().filter(|s| builtin_scheme(&s.name).is_none()))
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
/// at the symbol (`local`): they take the place of the scheme's entries of their key. With one of them all texts of its key
/// stay and are marked, so that none is lost.
pub fn place_again(symbols: &Symbols, s: &mut SymbolInst, scheme: &Scheme, id: &str) {
    let kept = |pp: &&PlacedProp| s.props.iter().any(|q| q.local && q.key == pp.key);
    let local: Vec<PlacedProp> = s.props.iter().filter(kept).map(|pp| PlacedProp { local: true, ..pp.clone() }).collect();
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

/// Marks the texts of a symbol of a scheme that differ from those it had `before` or are new, so that placing the scheme
/// again keeps them.
pub fn mark_changes(before: &SymbolInst, s: &mut SymbolInst) {
    if !s.scheme.is_empty() {
        s.props.iter_mut().filter(|pp| !before.props.contains(pp)).for_each(|pp| pp.local = true);
    }
}

/// Whether the text `pp` is just what the entry `e` of its scheme places at a symbol with the reference point `r`, apart
/// from the mark: the way to the scheme and back rounds its place.
fn is_as_placed(e: &PlacedProp, r: P, pp: &PlacedProp) -> bool {
    let e = placed(e, r);
    let off = e.offset - pp.offset;
    off.x.abs() < 0.001 && off.y.abs() < 0.001 && PlacedProp { offset: pp.offset, ..e } == PlacedProp { local: false, ..pp.clone() }
}

/// Takes the mark (`local`) away from the texts of the property `key` that are just what the scheme of their symbol places,
/// after the scheme took their settings: they follow the scheme again. A symbol whose texts of `key` are not one for one
/// those of the scheme (one differs, one was removed there) keeps the marks: placing the scheme again would lose one or
/// bring one back ([`place_again`]).
/// Released pages stay as they are.
pub fn unmark_as_placed(prj: &mut Project, key: &str) {
    let mut entries = std::collections::HashMap::<String, Vec<PlacedProp>>::new();
    for s in prj.whole_pages().flat_map(|pg| &pg.symbols) {
        if s.scheme.is_empty() || entries.contains_key(&s.scheme) || !s.props.iter().any(|pp| pp.local && pp.key == key) {
            continue;
        }
        let of_key = scheme(prj, &s.scheme).map(|x| x.entries.iter().filter(|e| e.key == key).cloned().collect());
        entries.insert(s.scheme.clone(), of_key.unwrap_or_default());
    }
    if entries.is_empty() {
        return;
    }
    let symbols = prj.symbol_table();
    let marked = |pp: &PlacedProp| pp.local && pp.key == key;
    let as_placed = |s: &SymbolInst| {
        let Some(list) = entries.get(&s.scheme).filter(|_| s.props.iter().any(marked)) else { return false };
        let r = reference(&symbols, s);
        let mut left: Vec<&PlacedProp> = list.iter().collect();
        let mut of_key = s.props.iter().filter(|pp| pp.key == key);
        of_key.all(|pp| left.iter().position(|e| is_as_placed(e, r, pp)).map(|i| left.swap_remove(i)).is_some()) && left.is_empty()
    };
    let editable = prj.editable_pages();
    let uses = |pg: &Page| editable.contains(&pg.id) && pg.symbols.iter().any(as_placed);
    for s in prj.whole_pages_mut_if(uses).flat_map(|pg| pg.symbols.iter_mut()) {
        if as_placed(s) {
            s.props.iter_mut().filter(|pp| marked(pp)).for_each(|pp| pp.local = false);
        }
    }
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
        prj.refuse_shadowed(KIND, n)?;
        if !prj.property_db.schemes.iter().any(|s| &s.name == n) {
            return Err(tr_fmt!("Unknown scheme: {}", n));
        }
    }
    let mut changed = Vec::new();
    let mut edited = prj.property_db.schemes.clone();
    // All: those the project shows, not one a standard shadows.
    let named = |s: &Scheme| if names.is_empty() { prj.shadowed(KIND, &s.name).is_none() } else { names.contains(&s.name) };
    for s in edited.iter_mut().filter(|s| named(s)) {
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
    prj.refuse_shadowed(KIND, &scheme.name)?;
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
    prj.refuse_shadowed(KIND, name)?;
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
    if scheme(prj, new_name).is_some() {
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
    prj.move_pin(KIND, name, new_name);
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
    prj.drop_general_pin(KIND, name);
}

/// Places the scheme `r` (ID or name) again at all symbols of editable pages that use
/// it, keeping their texts changed at the symbol ([`place_again`]). Returns the number of symbols updated.
pub fn reapply(prj: &mut Project, r: &str) -> usize {
    let symbols = prj.symbol_table();
    let Some(scheme) = scheme(prj, r).cloned() else { return 0 };
    let id = scheme_id(prj, &scheme);
    // By any ID a standard gives the scheme of this name; the reference stays as it is, an old one by name gets the ID.
    let ids: std::collections::HashSet<String> = names_by_id(prj).into_iter().filter(|(_, name)| *name == scheme.name).map(|(id, _)| id).collect();
    let editable = prj.editable_pages();
    let mut n = 0;
    for pg in prj.pages.iter_mut().filter(|pg| editable.contains(&pg.id)) {
        for s in pg.symbols.iter_mut().filter(|s| ids.contains(&s.scheme) || refers(&s.scheme, &scheme, &id)) {
            let held = if ids.contains(&s.scheme) { s.scheme.clone() } else { id.clone() };
            place_again(&symbols, s, &scheme, &held);
            n += 1;
        }
    }
    n
}

/// How many symbols have a text their scheme does not place, by the name of the scheme: the standards changed without the
/// symbols being placed again, by a merge of the files. Only on pages that can change: a released one keeps its texts.
/// Texts changed at a symbol (`local`) count for none, nor does one missing there or its place, which a turned symbol
/// changes. Nothing for a project without standards, nor for the built-in schemes, which no standard changes.
pub fn placed_otherwise(prj: &Project) -> std::collections::BTreeMap<String, usize> {
    let mut out = std::collections::BTreeMap::<String, usize>::new();
    if prj.standards == Default::default() {
        return out;
    }
    let mut schemes = std::collections::HashMap::<&str, Option<&Scheme>>::new();
    let like = |e: &PlacedProp, pp: &PlacedProp| e.key == pp.key && PlacedProp { offset: pp.offset, local: false, ..e.clone() } == *pp;
    for s in prj.pages.iter().filter(|pg| prj.page_editable(pg)).flat_map(|pg| &pg.symbols).filter(|s| !s.scheme.is_empty()) {
        let Some(scheme) = *schemes.entry(&s.scheme).or_insert_with(|| scheme(prj, &s.scheme).filter(|x| !x.builtin)) else { continue };
        if s.props.iter().any(|pp| !pp.local && !scheme.entries.iter().any(|e| like(e, pp))) {
            *out.entry(scheme.name.clone()).or_default() += 1;
        }
    }
    out
}

/// Applies a scheme (ID or name) to symbols by id (on editable pages). Returns the number changed.
pub fn apply_to(prj: &mut Project, r: &str, ids: &[u64]) -> Result<usize, String> {
    let symbols = prj.symbol_table();
    let scheme = scheme(prj, r).cloned().ok_or_else(|| tr_fmt!("Unknown scheme: {}", r))?;
    let id = scheme_id(prj, &scheme);
    let editable = prj.editable_pages();
    let mut n = 0;
    for pg in prj.pages.iter_mut().filter(|pg| editable.contains(&pg.id) && pg.symbols.iter().any(|s| ids.contains(&s.id))) {
        for s in pg.symbols.iter_mut().filter(|s| ids.contains(&s.id)) {
            apply_scheme(&symbols, s, &scheme, &id);
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests;
