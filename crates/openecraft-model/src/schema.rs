//! The registry of property definitions: the built-in table plus the project's own,
//! found by id, full name (`device.rated_voltage`) or short name (`rated_voltage`
//! within an object kind). A facade over `properties`, which keeps the text API and
//! the values; `docs/roadmap/plans/2-6-schema-registry.md`.

use crate::model::forms::FormItem;
use crate::model::properties::{ObjectClass, PropDef, PropId, Values};
use crate::model::symlib::SymbolList;
use crate::model::Project;
use crate::properties::{self, check_user_key, split_key};
use crate::symbols::{BlockRow, Prim};
use openecraft_i18n::tr_fmt;
use std::collections::HashMap;
use std::sync::OnceLock;

struct Builtin {
    by_name: HashMap<&'static str, usize>,
    by_short: HashMap<&'static str, Vec<usize>>,
}

fn builtin_index() -> &'static Builtin {
    static INDEX: OnceLock<Builtin> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut by_short: HashMap<&'static str, Vec<usize>> = HashMap::new();
        for (i, d) in properties::builtin().iter().enumerate() {
            by_short.entry(short_name(&d.key)).or_default().push(i);
        }
        Builtin { by_name: properties::builtin().iter().enumerate().map(|(i, d)| (d.key.as_str(), i)).collect(), by_short }
    })
}

/// The built-in definition with this full name.
pub fn builtin_by_name(name: &str) -> Option<&'static PropDef> {
    builtin_index().by_name.get(name).map(|&i| &properties::builtin()[i])
}

/// `rated_voltage` of `device.rated_voltage`; a name without a dot is its own short name.
pub fn short_name(name: &str) -> &str {
    name.split_once('.').map_or(name, |(_, s)| s)
}

/// Read access to every definition of a project. Built-in lookups use indexes made
/// once; the project's own definitions are few and searched in place.
#[derive(Clone, Copy)]
pub struct Schema<'a> {
    prj: &'a Project,
}

impl<'a> Schema<'a> {
    pub fn of(prj: &'a Project) -> Schema<'a> {
        Schema { prj }
    }

    fn own(&self) -> &'a [PropDef] {
        &self.prj.property_db.properties
    }

    /// Built-in definitions first, then the project's own.
    pub fn iter(&self) -> impl Iterator<Item = &'a PropDef> {
        properties::builtin().iter().chain(self.own().iter())
    }

    /// The definitions that apply to an object kind.
    pub fn all(&self, kind: ObjectClass) -> impl Iterator<Item = &'a PropDef> {
        self.iter().filter(move |d| applies(d, kind))
    }

    pub fn by_id(&self, id: PropId) -> Option<&'a PropDef> {
        if id.is_none() {
            return None;
        }
        if id.is_builtin() {
            return properties::builtin().get(id.0 as usize - 1);
        }
        self.own().iter().find(|d| d.id == id)
    }

    /// By full name, without index.
    pub fn by_name(&self, name: &str) -> Option<&'a PropDef> {
        builtin_by_name(name).or_else(|| self.own().iter().find(|d| d.key == name))
    }

    /// By the short name within a kind. `Ok(None)` = none; two definitions with the
    /// same short name are an error naming both.
    pub fn by_short_name(&self, kind: ObjectClass, short: &str) -> Result<Option<&'a PropDef>, String> {
        let builtin = builtin_index().by_short.get(short).into_iter().flatten().map(|&i| &properties::builtin()[i]);
        let own = self.own().iter().filter(|d| short_name(&d.key) == short);
        let mut found = builtin.chain(own).filter(|d| applies(d, kind));
        let first = found.next();
        match (first, found.next()) {
            (Some(a), Some(b)) => Err(tr_fmt!("{} is ambiguous: {} and {}", short, a.key, b.key)),
            (d, _) => Ok(d),
        }
    }
}

/// Whether a definition applies to objects of a kind.
pub fn applies(d: &PropDef, kind: ObjectClass) -> bool {
    if d.kinds.is_empty() { d.class == kind } else { d.kinds.contains(&kind) }
}

/// Gives a user defined property a new key. Its id stays and so do its values and
/// the property texts placed on pages; the formats of block properties and report
/// and view definitions that read it name it anew, as do the free texts of the pages with their translations, the
/// stamp, the conditions of the project's rules and the property arrangements, title blocks, plot frames, report forms,
/// page templates, comparison schemes and symbols of the project and of all its standards. Returns the number of values moved.
pub fn rename(prj: &mut Project, id: PropId, new_key: &str) -> Result<usize, String> {
    let Some(old) = Schema::of(prj).by_id(id).filter(|d| !d.builtin).map(|d| d.key.clone()) else {
        return Err(tr_fmt!("No user defined property {}", id.0));
    };
    if old == new_key {
        return Ok(0);
    }
    check_user_key(new_key)?;
    if Schema::of(prj).by_name(new_key).is_some() {
        return Err(tr_fmt!("{} is already defined", new_key));
    }
    let maps: Vec<&Values> = std::iter::once(&prj.info.properties)
        // A user defined key is never a field of a page or a symbol.
        .chain(prj.whole_pages().map(|pg| pg.values.rest()))
        .chain(prj.pages.iter().flat_map(|pg| pg.symbols.iter()).chain(prj.switched_off().flat_map(|item| item.symbols())).map(|s| s.values.rest()))
        .chain(prj.devices.values().map(|d| &d.values))
        .chain(prj.cables.iter().map(|c| &c.values))
        .chain(prj.property_db.functions.iter().map(|f| &f.defaults))
        .chain(std::iter::once(&prj.property_db.project_defaults))
        .chain(prj.whole_pages().flat_map(|pg| pg.regions.iter()).map(|r| &r.values))
        .collect();
    if maps.iter().any(|v| v.keys().any(|k| split_key(k).0 == new_key)) {
        return Err(tr_fmt!("{} already has values", new_key));
    }
    // The formats that read the property show its new name; their bindings keep their
    // meaning. Names no binding covers yet are bound first (a property defined after the
    // format that reads it), and a text that cannot say the new name stops the rename.
    for (i, f) in crate::block_format::rebound(prj) {
        prj.property_db.properties[i].format = f;
    }
    let reports = report_formats(prj, id);
    // A placeholder may say the short name (`forms::placeholder`): that stops with the rename.
    let short = short_name(&old).to_string();
    let by_short = |class| Schema::of(prj).by_short_name(class, &short).ok().flatten();
    let own_short = !prj.info.properties.contains_key(&short) && properties::valid_key(prj, &short).is_none();
    let own_short = own_short && by_short(ObjectClass::Project).or_else(|| by_short(ObjectClass::Page)).is_some_and(|d| d.id == id);
    if let Some(d) = prj.property_db.properties.iter_mut().find(|d| d.id == id) {
        d.key = new_key.into();
    }
    let renamed: Result<Vec<(usize, crate::model::properties::FormatDef)>, String> = prj
        .property_db
        .properties
        .iter()
        .enumerate()
        .filter(|(_, d)| d.format.bindings.iter().any(|b| b.id == id))
        .map(|(i, d)| crate::block_format::renamed(prj, d, id, &old, new_key).map(|f| (i, f)))
        .collect();
    let renamed = renamed.and_then(|formats| Ok((formats, report_texts(prj, &reports, id, &old, new_key)?)));
    let (renamed, texts) = match renamed {
        Ok(r) => r,
        Err(e) => {
            if let Some(d) = prj.property_db.properties.iter_mut().find(|d| d.id == id) {
                d.key = old;
            }
            return Err(e);
        }
    };
    let names = NewKey { old: &old, new: new_key, short: own_short.then_some(short.as_str()) };
    let mut n = 0;
    let mut values = |v: &mut Values| n += names.values(v);
    values(&mut prj.info.properties);
    prj.whole_pages_mut().for_each(|pg| pg.values.edit(&mut values));
    prj.each_symbol_mut(&mut |s| s.values.edit(&mut values));
    prj.devices.update(|_, d| values(&mut d.values));
    prj.cables.iter_mut().for_each(|c| values(&mut c.values));
    prj.property_db.functions.iter_mut().for_each(|f| values(&mut f.defaults));
    values(&mut prj.property_db.project_defaults);
    prj.whole_pages_mut().flat_map(|pg| pg.regions.iter_mut()).for_each(|r| values(&mut r.values));
    prj.each_symbol_mut(&mut |s| s.props.iter_mut().for_each(|pp| names.placed(pp)));
    prj.each_cable_def_mut(&mut |c| names.shown(c));
    rename_in_texts_and_rules(prj, names);
    rename_in_items(prj, names);
    for (i, f) in renamed {
        prj.property_db.properties[i].format = f;
    }
    for (r, i, text) in texts {
        let format = match r {
            Defined::Report(0, r) => prj.forms.report_defs[r].formats_mut().nth(i),
            Defined::Report(shelf, r) => prj.standards.libraries.values_mut().nth(shelf - 1).and_then(|l| l.report_definition[r].formats_mut().nth(i)),
            Defined::View(v) => prj.forms.view_defs[v].formats_mut().nth(i),
            Defined::Scheme(shelf, s, rule) => {
                let schemes = match shelf {
                    0 => Some(&mut prj.comparison_schemes),
                    _ => prj.standards.libraries.values_mut().nth(shelf - 1).map(|l| &mut l.comparison_scheme),
                };
                schemes.map(|all| &mut all[s].kinds[rule].keys[i].format)
            }
        };
        if let Some(f) = format {
            *f = text;
        }
    }
    Ok(n)
}

/// The new key of a property that is renamed, for everything that names the old one.
#[derive(Clone, Copy)]
struct NewKey<'a> {
    old: &'a str,
    new: &'a str,
    /// The short name, when it means this property in a placeholder.
    short: Option<&'a str>,
}

impl NewKey<'_> {
    /// The new form of the key `k`, with its index; none for the key of another property.
    fn moved(self, k: &str) -> Option<String> {
        (split_key(k).0 == self.old).then(|| format!("{}{}", self.new, &k[self.old.len()..]))
    }

    /// Moves the values of the property and returns their number.
    fn values(self, v: &mut Values) -> usize {
        let keys: Vec<String> = v.keys().filter(|k| self.moved(k).is_some()).cloned().collect();
        for k in &keys {
            if let (Some(val), Some(to)) = (v.remove(k), self.moved(k)) {
                v.insert(to, val);
            }
        }
        keys.len()
    }

    fn placed(self, pp: &mut crate::model::PlacedProp) {
        if let Some(k) = self.moved(&pp.key) {
            pp.key = k;
        }
    }

    fn shown(self, c: &mut crate::model::CableDef) {
        for k in c.shown.iter_mut().flatten() {
            if let Some(to) = self.moved(k) {
                *k = to;
            }
        }
    }

    /// A text with the placeholders of the property named anew; none when nothing changes.
    fn filled(self, text: &str) -> Option<String> {
        with_placeholders(text, &|key| self.moved(key).or_else(|| (self.short == Some(key)).then(|| self.new.to_string())))
    }
}

/// [`rename`] in the lines of the dictionary, which are found by the text: those that name the property.
fn rename_lines<V>(lines: &mut std::collections::BTreeMap<String, V>, names: NewKey) {
    let moved: Vec<(String, String)> = lines.keys().filter_map(|line| Some((line.clone(), names.filled(line)?))).collect();
    for (line, to) in moved {
        if let Some(entry) = lines.remove(&line) {
            lines.entry(to).or_insert(entry);
        }
    }
}

/// [`rename`] in the free texts of the pages with their translations, the stamp and the conditions of the project's rules.
fn rename_in_texts_and_rules(prj: &mut Project, names: NewKey) {
    let refilled = |x: &mut crate::model::TextItem| {
        if let Some(t) = names.filled(&x.text) {
            x.text = t;
        }
    };
    // Also those an option switches off. Other pages are not copied where they are shared.
    let reads = |pg: &crate::model::Page| pg.texts.iter().any(|x| names.filled(&x.text).is_some());
    prj.whole_pages_mut_if(reads).flat_map(|pg| pg.texts.iter_mut()).for_each(refilled);
    prj.each_switched_off_mut(&mut |item| {
        if let crate::options::Item::Text(x) = item {
            refilled(x);
        }
    });
    let languages = &mut prj.languages;
    rename_lines(&mut languages.dictionary, names);
    rename_lines(&mut languages.machine, names);
    rename_lines(&mut languages.keep, names);
    // The kinds of texts that are not translated: the kind of the object before the key.
    let renamed = |k: &str| k.split_once('.').and_then(|(holder, key)| Some(format!("{holder}.{}", names.moved(key)?)));
    languages.skip_texts = std::mem::take(&mut languages.skip_texts).into_iter().map(|(k, v)| (renamed(&k).unwrap_or(k), v)).collect();
    for text in languages.dictionary.values_mut().flat_map(|entry| entry.values_mut()) {
        if let Some(t) = names.filled(text) {
            *text = t;
        }
    }
    let stamp = &mut prj.forms.stamp;
    for text in [&mut stamp.draft, &mut stamp.review, &mut stamp.approved, &mut stamp.released] {
        if let Some(t) = names.filled(text) {
            *text = t;
        }
    }
    // A condition names a property of the project as `prop:key`, by its full key alone.
    for check in prj.electrical.rule_sets.iter_mut().flat_map(|set| set.checks.iter_mut()) {
        for condition in check.when.iter_mut().chain(std::iter::once(&mut check.require)) {
            if let Some(k) = condition.field.strip_prefix("prop:").and_then(|k| names.moved(k)) {
                condition.field = format!("prop:{k}");
            }
        }
    }
}

/// [`rename`] in the items of the project and of every standard, also of one no list names.
fn rename_in_items(prj: &mut Project, names: NewKey) {
    let moved = |k: &str| names.moved(k);
    let rekeyed = |v: &mut Values| names.values(v);
    let rekey = |pp: &mut crate::model::PlacedProp| names.placed(pp);
    let refilled = |text: &mut String| {
        if let Some(t) = names.filled(text) {
            *text = t;
        }
    };
    let libraries = &mut prj.standards.libraries;
    let schemes = prj.property_db.schemes.iter_mut().chain(libraries.values_mut().flat_map(|l| l.property_scheme.iter_mut()));
    schemes.flat_map(|s| s.entries.iter_mut()).for_each(rekey);
    let title_blocks = prj.forms.title_blocks.iter_mut().chain(libraries.values_mut().flat_map(|l| l.title_block.iter_mut()));
    let drawn = |item: &mut FormItem| {
        if let FormItem::Text { text, .. } | FormItem::Qr { text, .. } = item {
            refilled(text);
        }
    };
    title_blocks.flat_map(|b| b.items.iter_mut()).for_each(drawn);
    let forms = prj.forms.reports.values_mut().chain(prj.forms.schemes.iter_mut().map(|s| &mut s.form));
    let held = libraries.values_mut().flat_map(|l| l.report_form.values_mut().chain(l.report_scheme.iter_mut().map(|s| &mut s.form)));
    for layout in forms.chain(held).filter_map(|f| f.layout.as_mut()) {
        layout.header.iter_mut().chain(&mut layout.row).for_each(drawn);
    }
    let frames = prj.forms.frames.iter_mut().chain(libraries.values_mut().flat_map(|l| l.plot_frame.iter_mut()));
    for prim in frames.flat_map(|f| f.artwork.iter_mut()) {
        match prim {
            Prim::Text { text, .. } => refilled(text),
            _ => rename_in_block(prim, &moved),
        }
    }
    // A list whose symbols do not name the property stays shared with the snapshots.
    let symbols = |list: &mut SymbolList| {
        let mut next = list.clone();
        for u in next.iter_mut() {
            rekeyed(&mut u.default_values);
            u.prims.iter_mut().for_each(|p| rename_in_block(p, &moved));
        }
        if next != *list {
            *list = next;
        }
    };
    symbols(&mut prj.symbols);
    libraries.values_mut().for_each(|l| symbols(&mut l.symbol));
    for t in prj.page_templates.iter_mut().chain(libraries.values_mut().flat_map(|l| l.page_template.iter_mut())) {
        rekeyed(&mut t.values);
        let content = &mut t.content;
        for s in &mut content.symbols {
            s.values.edit(rekeyed);
            s.props.iter_mut().for_each(rekey);
        }
        content.cable_defs.iter_mut().for_each(|c| names.shown(c));
        content.devices.values_mut().for_each(|d| _ = rekeyed(&mut d.values));
        content.cables.iter_mut().for_each(|c| _ = rekeyed(&mut c.values));
        content.regions.iter_mut().for_each(|r| _ = rekeyed(&mut r.values));
        content.texts.iter_mut().for_each(|x| refilled(&mut x.text));
        symbols(&mut content.symbol_defs);
    }
    let comparisons = prj.comparison_schemes.iter_mut().chain(libraries.values_mut().flat_map(|l| l.comparison_scheme.iter_mut()));
    for p in comparisons.flat_map(|s| s.kinds.iter_mut()).flat_map(|r| r.properties.iter_mut()) {
        if let Some(k) = moved(p) {
            *p = k;
        }
    }
}

/// Gives the rows of a property block that name a property the name `moved` has for it, also in a graphic drawn on a
/// condition.
fn rename_in_block(prim: &mut Prim, moved: &dyn Fn(&str) -> Option<String>) {
    match prim {
        Prim::PropertyBlock(block) => {
            for row in &mut block.rows {
                if let BlockRow::Property(key) = row {
                    if let Some(k) = moved(key) {
                        *key = k;
                    }
                }
            }
        }
        Prim::When { draw, .. } => rename_in_block(draw, moved),
        _ => {}
    }
}

/// `text` with the property of every placeholder `{prop:key}` that `named` gives another name; none when nothing
/// changes. `{{` and `}}` stand for a brace, as where the placeholders are filled.
fn with_placeholders(text: &str, named: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let mut out = String::new();
    let mut changed = false;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let end = (c == '{' && !rest.starts_with("{{")).then(|| rest.find('}')).flatten();
        let to = end.and_then(|end| named(rest[1..end].trim().strip_prefix("prop:")?));
        let taken = match (end, to) {
            (Some(end), Some(to)) => {
                out.push_str(&format!("{{prop:{to}}}"));
                changed = true;
                rest = &rest[end + 1..];
                continue;
            }
            (Some(end), None) => end + 1,
            _ if rest.starts_with("{{") || rest.starts_with("}}") => 2,
            _ => c.len_utf8(),
        };
        out.push_str(&rest[..taken]);
        rest = &rest[taken..];
    }
    changed.then_some(out)
}

/// A report definition of the project or of one of its standards, a view definition of the project, or a rule of a
/// comparison scheme of the project or of one of its standards, by its index.
#[derive(Clone, Copy)]
enum Defined {
    /// Of which of [`Project::shelves`] (0: General), and which of its definitions.
    Report(usize, usize),
    View(usize),
    /// Of which shelf, which of its comparison schemes and which rule of it.
    Scheme(usize, usize, usize),
}

impl Defined {
    /// The classes its formats read.
    fn classes(self, prj: &Project) -> Vec<ObjectClass> {
        use crate::block_format::{classes_of, root_classes};
        let shelf = |n: usize| prj.shelves().nth(n).expect("a shelf of the project");
        match self {
            Defined::Report(n, r) => root_classes(&shelf(n).report_definition[r].root),
            Defined::View(v) => root_classes(&prj.forms.view_defs[v].root),
            Defined::Scheme(n, s, rule) => classes_of(&PropDef { class: shelf(n).comparison_scheme[s].kinds[rule].kind.class(), ..Default::default() }),
        }
    }
}

/// The formats of the report definitions and the comparison schemes, those of the standards too, and of the view definitions that read the property `id`: the definition, the index
/// of the format in it, the place its text begins in the format bound ([`ReportDef::at_object`]), and a property
/// of the name of the definition that has this format.
///
/// [`ReportDef::at_object`]: crate::model::forms::ReportDef::at_object
fn report_formats(prj: &Project, id: PropId) -> Vec<(Defined, usize, usize, PropDef)> {
    let defs = prj.shelves().enumerate().flat_map(|(shelf, s)| s.report_definition.iter().enumerate().map(move |(r, def)| (Defined::Report(shelf, r), def)));
    let reports = defs.map(|(at, def)| (at, &def.name, def.formats().enumerate().map(|(i, text)| def.at_object(i, text)).collect::<Vec<_>>()));
    let views = prj.forms.view_defs.iter().enumerate().map(|(v, def)| (Defined::View(v), &def.name, def.formats().map(|text| (text.clone(), 0)).collect()));
    let schemes = prj.shelves().enumerate().flat_map(|(shelf, s)| s.comparison_scheme.iter().enumerate().map(move |(i, scheme)| (shelf, i, scheme)));
    let keys = schemes.flat_map(|(shelf, i, scheme)| {
        let rules = scheme.kinds.iter().enumerate();
        rules.map(move |(r, rule)| (Defined::Scheme(shelf, i, r), &scheme.name, rule.keys.iter().map(|k| (k.format.clone(), 0)).collect::<Vec<_>>()))
    });
    let mut out = Vec::new();
    for (r, name, formats) in reports.chain(views).chain(keys) {
        let classes = r.classes(prj);
        for (i, (text, start)) in formats.into_iter().enumerate() {
            let d = PropDef { key: name.clone(), ..Default::default() };
            // A text that does not parse reads nothing.
            let Ok(format) = crate::block_format::bind_in(prj, &classes, &text, &[]) else { continue };
            if format.bindings.iter().any(|b| b.id == id && b.start >= start) {
                out.push((r, i, start, PropDef { format, ..d }));
            }
        }
    }
    out
}

/// The texts of [`report_formats`] after the rename, with their places.
fn report_texts(prj: &Project, formats: &[(Defined, usize, usize, PropDef)], id: PropId, old: &str, new_key: &str) -> Result<Vec<(Defined, usize, String)>, String> {
    let own_text = |start: usize, before: &PropDef, after: crate::model::properties::FormatDef| -> String {
        if start == 0 {
            return after.text;
        }
        // The set before the text may have grown or shrunk with the name.
        let spans = before.format.bindings.iter().zip(&after.bindings).filter(|(b, _)| b.start < start);
        let start = spans.fold(start, |at, (b, a)| at + (a.end - a.start) - (b.end - b.start));
        after.text[start..after.text.len() - crate::model::forms::ReportDef::AFTER.len()].to_string()
    };
    let renamed = |r: Defined, d: &PropDef| {
        let classes = r.classes(prj);
        crate::block_format::renamed_in(prj, &classes, d, id, old, new_key)
    };
    formats.iter().map(|(r, i, start, d)| renamed(*r, d).map(|f| (*r, *i, own_text(*start, d, f)))).collect()
}

/// Removes a user defined property with its values by id (see `properties::undefine`).
pub fn remove(prj: &mut Project, id: PropId) -> Result<usize, String> {
    let key = Schema::of(prj).by_id(id).filter(|d| !d.builtin).map(|d| d.key.clone());
    match key {
        Some(k) => properties::undefine(prj, &k),
        None => Err(tr_fmt!("No user defined property {}", id.0)),
    }
}

pub mod path;

#[cfg(test)]
mod tests;
