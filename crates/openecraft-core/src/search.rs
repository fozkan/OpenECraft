//! Project-wide find and replace (in the spirit of EPLAN's Find): page names and
//! descriptions, device tags, function texts, free texts, wire numbers, terminals,
//! cables, part numbers and the values of defined properties (found by key or name,
//! compared in their units: `> 2 kW`), potentials and macro boxes; as text, with the
//! wildcards `*` and `?` or as a regular expression, in the whole project, on pages or
//! in a structure node. Replacing changes texts only (free texts, function texts,
//! page, device and cable descriptions) and leaves released pages alone; tags are
//! renamed with `ops::rename_device`.

use crate::model::properties::{ObjectClass, PropDef};
use crate::model::{Page, Project};
use crate::properties::{self, Object};
use crate::schema::path::{self, Comparison, Path};
use crate::format_lang::{self, Search};
use crate::schema::{applies, Schema};
use crate::structure::Dt;
use crate::symbols::Func;
use openecraft_i18n::{tr, tr_fmt};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    /// Page name or description.
    Page,
    Device,
    FunctionText,
    /// Free text on a page.
    Text,
    WireNumber,
    Terminal,
    Cable,
    Part,
    /// Device or cable description.
    Description,
    /// Value of a property defined by the project (or the named one).
    Property,
    /// Name of a potential: at its connection points, or its definition when it has none.
    Potential,
    /// Name of a macro box (the macro placed there).
    Macro,
}

/// How the text of a query is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// As it is written, anywhere in a text.
    #[default]
    Text,
    /// `*` stands for any characters but blanks, `?` for one of them; the pattern begins and
    /// ends where a word does, so `M1*` finds `-M1` and `-M12`, not `-KM1`.
    Wildcard,
    /// A regular expression.
    Regex,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Text, Mode::Wildcard, Mode::Regex];
    pub const KEYS: [&'static str; 3] = ["text", "wildcard", "regex"];

    pub fn from_key(key: &str) -> Option<Mode> {
        Mode::ALL.into_iter().zip(Mode::KEYS).find(|(_, k)| *k == key).map(|(m, _)| m)
    }
}

impl Kind {
    pub const ALL: [Kind; 12] =
        [Kind::Page, Kind::Device, Kind::FunctionText, Kind::Text, Kind::WireNumber, Kind::Terminal, Kind::Cable, Kind::Part, Kind::Description, Kind::Property, Kind::Potential, Kind::Macro];

    pub fn code(self) -> &'static str {
        match self {
            Kind::Page => "page",
            Kind::Device => "device",
            Kind::FunctionText => "function_text",
            Kind::Text => "text",
            Kind::WireNumber => "wire_number",
            Kind::Terminal => "terminal",
            Kind::Cable => "cable",
            Kind::Part => "part",
            Kind::Description => "description",
            Kind::Property => "property",
            Kind::Potential => "potential",
            Kind::Macro => "macro",
        }
    }

    pub fn from_code(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.code() == s.trim().to_ascii_lowercase())
    }

    /// Kinds whose texts can be replaced.
    pub fn replaceable(self) -> bool {
        matches!(self, Kind::Page | Kind::FunctionText | Kind::Text | Kind::Description)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub text: String,
    pub mode: Mode,
    pub case_sensitive: bool,
    /// Only whole words (bounded by anything but letters, digits and `_`).
    pub whole_word: bool,
    /// Kinds searched; empty = all.
    pub kinds: Vec<Kind>,
    /// Restricts [`Kind::Property`] to the property with this key or name (built-in ones too).
    pub property: String,
    /// With `property`: instead of the text, the values that satisfy this comparison
    /// (`> 2 kW`, in the units of the property). Check with [`check`].
    pub compare: String,
    /// Only what is on the pages with these ids; empty = the whole project.
    pub pages: Vec<u64>,
    /// Only what lies in this structure node (`=A1`, `=A1+L1`): devices, terminals and cables by their
    /// tag, everything else by its page; empty = everywhere.
    pub structure: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub kind: Kind,
    /// Page index, if the hit is on a page.
    pub page: Option<usize>,
    /// Id of the item (symbol, wire, text, cable); 0 for pages and devices without one.
    pub item: u64,
    /// The text that matched.
    pub text: String,
}

/// `hay` lower-cased character by character, with the byte offset in `hay` for every
/// byte offset of the result where the lower case form of a character starts (and for
/// its end); `None` inside such a form.
fn folded(hay: &str) -> (String, Vec<Option<usize>>) {
    let mut out = String::with_capacity(hay.len());
    let mut offsets = Vec::with_capacity(hay.len() + 1);
    for (i, c) in hay.char_indices() {
        offsets.push(Some(i));
        out.extend(c.to_lowercase());
        offsets.resize(out.len(), None);
    }
    offsets.push(Some(hay.len()));
    (out, offsets)
}

impl Query {
    pub fn new(text: &str) -> Query {
        Query { text: text.into(), ..Default::default() }
    }

    fn wants(&self, k: Kind) -> bool {
        self.kinds.is_empty() || self.kinds.contains(&k)
    }

    /// The pattern of a query that is not plain text; `None` for plain or no text.
    fn pattern(&self) -> Result<Option<Search>, String> {
        if self.text.is_empty() {
            return Ok(None);
        }
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || "_*?".contains(c));
        let (pattern, before, after) = match self.mode {
            Mode::Text => return Ok(None),
            Mode::Wildcard => (self.text.chars().map(|c| match c {
                '*' => r"\S*".to_string(),
                '?' => r"\S".to_string(),
                c => format_lang::escape(c.encode_utf8(&mut [0; 4])),
            }).collect::<String>(), word(self.text.chars().next()), word(self.text.chars().next_back())),
            Mode::Regex => (self.text.clone(), self.whole_word, self.whole_word),
        };
        let flags = if self.case_sensitive { "" } else { "i" };
        // The pattern alone first, so that an error names it as written.
        let alone = Search::new(&pattern, flags)?;
        if !before && !after {
            return Ok(Some(alone));
        }
        let (before, after) = (if before { r"(?<!\w)" } else { "" }, if after { r"(?!\w)" } else { "" });
        Search::new(&format!("{before}(?:{pattern}){after}"), flags).map(Some)
    }

    /// Byte ranges of the matches in `hay`.
    fn ranges(&self, hay: &str) -> Result<Vec<(usize, usize)>, String> {
        if self.mode != Mode::Text {
            return self.pattern()?.map_or_else(|| Ok(Vec::new()), |p| p.ranges(hay));
        }
        Ok(self.text_ranges(hay))
    }

    fn text_ranges(&self, hay: &str) -> Vec<(usize, usize)> {
        if self.text.is_empty() {
            return Vec::new();
        }
        let (h, n, offsets) = if self.case_sensitive {
            (hay.to_string(), self.text.clone(), None)
        } else {
            let (h, offsets) = folded(hay);
            (h, self.text.chars().flat_map(char::to_lowercase).collect(), Some(offsets))
        };
        // Lower-casing can change byte lengths: positions in `h` back to `hay`.
        let original = |k: usize| match &offsets {
            Some(o) => o[k],
            None => Some(k),
        };
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(at) = h[from..].find(&n) {
            let (a, b) = (from + at, from + at + n.len());
            // Matches that begin or end inside the lower case form of one character are none.
            if let (Some(oa), Some(ob)) = (original(a), original(b)) {
                if !self.whole_word || (!word(hay[..oa].chars().next_back()) && !word(hay[ob..].chars().next())) {
                    out.push((oa, ob));
                }
            }
            from = b.max(a + 1);
            while from < h.len() && !h.is_char_boundary(from) {
                from += 1;
            }
        }
        out
    }

    /// Whether `hay` matches; an error for a pattern that is none or that needs too long.
    pub fn matches(&self, hay: &str) -> Result<bool, String> {
        Ok(!hay.is_empty() && !self.ranges(hay)?.is_empty())
    }

    /// `hay` with every match replaced by `with`; None without a match. In a regular expression
    /// `$1` or `${name}` of `with` is a group of the match and `$$` a dollar.
    pub fn replace(&self, hay: &str, with: &str) -> Result<Option<String>, String> {
        let found: Vec<(usize, usize, String)> = match self.mode {
            Mode::Regex => self.pattern()?.map_or_else(|| Ok(Vec::new()), |p| p.expand(hay, with))?,
            _ => self.ranges(hay)?.into_iter().map(|(a, b)| (a, b, with.to_string())).collect(),
        };
        if found.is_empty() {
            return Ok(None);
        }
        let mut out = String::new();
        let mut last = 0;
        for (a, b, new) in found {
            out.push_str(&hay[last..a]);
            out.push_str(&new);
            last = b;
        }
        out.push_str(&hay[last..]);
        Ok(Some(out))
    }
}

/// The definitions `name` denotes: a key, a short name of an object class or a title.
fn named<'a>(prj: &'a Project, name: &str) -> Result<Vec<&'a PropDef>, String> {
    let schema = Schema::of(prj);
    let name = name.trim();
    if let Some(d) = schema.by_name(name) {
        return Ok(vec![d]);
    }
    let mut out: Vec<&PropDef> = Vec::new();
    for class in OBJECTS {
        if let Some(d) = schema.by_short_name(class, name)? {
            if !out.iter().any(|o| o.id == d.id) {
                out.push(d);
            }
        }
    }
    if out.is_empty() {
        out = schema.iter().filter(|d| d.title().eq_ignore_ascii_case(name)).collect();
    }
    if out.is_empty() {
        return Err(tr_fmt!("Unknown property: {}", name));
    }
    Ok(out)
}

/// Classes of the objects whose properties are searched.
const OBJECTS: [ObjectClass; 5] = [ObjectClass::Project, ObjectClass::Page, ObjectClass::Device, ObjectClass::Cable, ObjectClass::Part];

/// Whether a query can be used: its pattern reads, its property has a definition, a comparison
/// names one and reads, its structure node names an identifier.
pub fn check(prj: &Project, q: &Query) -> Result<(), String> {
    q.pattern()?;
    let node = q.structure.trim();
    if !node.is_empty() && Dt::parse_structure(node).structure().is_empty() {
        return Err(tr_fmt!("Not a structure: {} (e.g. =A1+L1)", node));
    }
    let defs = if q.property.trim().is_empty() { Vec::new() } else { named(prj, &q.property)? };
    if !q.compare.trim().is_empty() {
        if q.property.trim().is_empty() {
            return Err(tr("Give the property to compare").to_string());
        }
        let compare = Comparison::parse(&q.compare)?;
        let fits: Vec<_> = defs.iter().map(|d| compare.fits(d)).collect();
        if let Some(Err(e)) = fits.iter().find(|r| r.is_err()).filter(|_| fits.iter().all(Result::is_err)) {
            return Err(e.clone());
        }
    }
    Ok(())
}

/// The part of the project a query looks at.
struct Scope {
    /// Page indices; `None`: all.
    pages: Option<BTreeSet<usize>>,
    node: Option<Dt>,
}

impl Scope {
    fn of(prj: &Project, q: &Query) -> Scope {
        let pages = (!q.pages.is_empty()).then(|| prj.pages.iter().enumerate().filter(|(_, p)| q.pages.contains(&p.id)).map(|(i, _)| i).collect());
        let node = Some(q.structure.trim()).filter(|n| !n.is_empty()).map(Dt::parse_structure);
        Scope { pages, node }
    }

    fn whole(&self) -> bool {
        self.pages.is_none() && self.node.is_none()
    }

    fn on(&self, page: usize) -> bool {
        self.pages.as_ref().is_none_or(|p| p.contains(&page))
    }

    /// Something without a tag on the page.
    fn page(&self, prj: &Project, page: usize) -> bool {
        self.on(page) && self.node.as_ref().is_none_or(|n| Dt::of_page(&prj.pages[page]).lies_in(n))
    }

    /// The structure of the tag, completed by its page; the pages are not looked at.
    fn tag(&self, prj: &Project, page: Option<usize>, tag: &str) -> bool {
        self.node.as_ref().is_none_or(|n| match page {
            Some(p) => Dt::parse(&crate::structure::complete(&prj.pages[p], tag)).lies_in(n),
            None => Dt::parse(tag).lies_in(n),
        })
    }

    /// Whether the device or cable `tag` is in the scope, and where it is first (page, item): on a page of
    /// the scope, `place` being where it is on a page.
    fn placed(&self, prj: &Project, tag: &str, place: impl Fn(&Page) -> Option<u64>) -> Option<Option<(usize, u64)>> {
        let at = prj.pages.iter().enumerate().filter(|(i, _)| self.on(*i)).find_map(|(i, pg)| place(pg).map(|id| (i, id)));
        ((self.pages.is_none() || at.is_some()) && self.tag(prj, at.map(|a| a.0), tag)).then_some(at)
    }

    fn device(&self, prj: &Project, tag: &str) -> Option<Option<(usize, u64)>> {
        self.placed(prj, tag, |pg| pg.symbols.iter().find(|s| s.tag == tag).map(|s| s.id))
    }

    fn cable(&self, prj: &Project, tag: &str) -> bool {
        self.whole() || self.placed(prj, tag, |pg| pg.cable_defs.iter().find(|d| d.cable == tag).map(|d| d.id).or_else(|| pg.wires.iter().find(|w| w.cable == tag).map(|w| w.id))).is_some()
    }
}

/// The hits of [`Kind::Property`]: the values of the properties of every object of the scope.
fn find_properties(prj: &Project, q: &Query, scope: &Scope, out: &mut Vec<Hit>) -> Result<(), String> {
    let defs = if q.property.trim().is_empty() { None } else { Some(named(prj, &q.property)?) };
    let compare = Some(&q.compare).filter(|c| !c.trim().is_empty()).and_then(|c| Comparison::parse(c).ok());
    for class in OBJECTS {
        let class_defs: Vec<&PropDef> = match &defs {
            Some(d) => d.iter().copied().filter(|d| applies(d, class)).collect(),
            None => Schema::of(prj).all(class).filter(|d| !d.builtin).collect(),
        };
        if class_defs.is_empty() {
            continue;
        }
        // What a list counts at an object is found once for all its entries.
        let _kept = class_defs.iter().any(|d| d.is_list()).then(|| properties::keep_device_symbols(prj));
        for obj in path::objects(prj, class) {
            // Where the object is, when it is in the scope; asked only for one that matches.
            let place = || match &obj {
                Object::Page(id) => prj.pages.iter().position(|p| p.id == *id).filter(|&p| scope.page(prj, p)).map(|p| Some((p, 0))),
                Object::Device(tag) => scope.device(prj, tag),
                Object::Cable(tag) => scope.cable(prj, tag).then_some(None),
                _ => scope.whole().then_some(None),
            };
            for d in &class_defs {
                for key in properties::keys_at(prj, &obj, d) {
                    let text = properties::display(prj, &obj, &key);
                    let hit = match &compare {
                        Some(c) => Path::parse(&key).and_then(|p| path::resolve_with_unit(prj, &obj, &p)).and_then(|(v, u)| c.matches(&v, u)).unwrap_or(false),
                        None => q.matches(&text)?,
                    };
                    if let Some(at) = hit.then(place).flatten() {
                        out.push(Hit { kind: Kind::Property, page: at.map(|a| a.0), item: at.map_or(0, |a| a.1), text: format!("{}: {} = {}", obj.title(prj), d.title_of(&key), text.replace('\n', " ")) });
                    }
                }
            }
        }
    }
    Ok(())
}

/// Everything in the scope of the query that matches, in page order (project-wide hits last);
/// a query that cannot be used ([`check`]) is an error.
pub fn find(prj: &Project, q: &Query) -> Result<Vec<Hit>, String> {
    check(prj, q)?;
    let scope = Scope::of(prj, q);
    let mut out = Vec::new();
    let mut devices: BTreeSet<String> = BTreeSet::new();
    let mut numbers: BTreeSet<String> = BTreeSet::new();
    let mut potentials: BTreeSet<String> = BTreeSet::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(i, _)| scope.on(*i)) {
        let here = scope.page(prj, pi);
        let mut hit = |kind, item, text: String| out.push(Hit { kind, page: Some(pi), item, text });
        if here && q.wants(Kind::Page) && (q.matches(&pg.name)? || q.matches(&pg.description)?) {
            hit(Kind::Page, 0, format!("{} {}", pg.name, pg.description).trim().to_string());
        }
        for s in &pg.symbols {
            let func = prj.symbol(&s.sym).map(|d| s.func(&d));
            if func == Some(Func::Potential) && here && q.wants(Kind::Potential) && q.matches(&s.label)? {
                potentials.insert(s.label.clone());
                hit(Kind::Potential, s.id, s.label.clone());
            }
            if !(if s.tag.is_empty() { here } else { scope.tag(prj, Some(pi), &s.tag) }) {
                continue;
            }
            if func == Some(Func::Terminal) || matches!(func, Some(Func::Plug(_))) {
                let t = format!("{}:{}", s.tag, if func == Some(Func::Terminal) { prj.terminal_key(s) } else { s.label.clone() });
                if q.wants(Kind::Terminal) && q.matches(&t)? {
                    hit(Kind::Terminal, s.id, t);
                }
            } else if q.wants(Kind::Device) && q.matches(&s.tag)? && devices.insert(s.tag.clone()) {
                hit(Kind::Device, s.id, s.tag.clone());
            }
            if !s.is_placement() && q.wants(Kind::FunctionText) && q.matches(&s.function_text)? {
                hit(Kind::FunctionText, s.id, s.function_text.replace('\n', " "));
            }
        }
        if !here {
            continue;
        }
        if q.wants(Kind::Text) {
            for t in &pg.texts {
                if q.matches(&t.text)? {
                    hit(Kind::Text, t.id, t.text.replace('\n', " "));
                }
            }
        }
        if q.wants(Kind::Macro) {
            for m in &pg.macro_boxes {
                if q.matches(&m.name)? {
                    // A box is seen only by what the macro placed.
                    let item = m.items.iter().copied().find(|id| crate::options::item_ids(pg).contains(id)).unwrap_or(0);
                    hit(Kind::Macro, item, format!("{} {}", m.name, m.variant).trim().to_string());
                }
            }
        }
        if q.wants(Kind::WireNumber) {
            // The number of a connection is on its definition points; the hit is their wire.
            for c in &pg.conn_defs {
                if q.matches(&c.number)? && pg.wires.iter().any(|w| w.id == c.line && c.lies_on(w)) && numbers.insert(c.number.clone()) {
                    hit(Kind::WireNumber, c.line, c.number.clone());
                }
            }
        }
    }
    let everywhere = |kind, item, text| Hit { kind, page: None, item, text };
    if q.wants(Kind::Potential) && scope.whole() {
        for d in &prj.potentials {
            if q.matches(&d.name)? && potentials.insert(d.name.clone()) {
                out.push(everywhere(Kind::Potential, 0, d.name.clone()));
            }
        }
    }
    for c in &prj.cables {
        let named = q.wants(Kind::Cable) && (q.matches(&c.tag)? || q.matches(&c.cable_type)?);
        let described = q.wants(Kind::Description) && q.matches(&c.description)?;
        if (named || described) && !scope.cable(prj, &c.tag) {
            continue;
        }
        if named {
            out.push(everywhere(Kind::Cable, c.id, format!("{} {}", c.tag, c.cable_type).trim().to_string()));
        }
        if described {
            out.push(everywhere(Kind::Description, c.id, format!("{}: {}", c.tag, c.description)));
        }
    }
    for (tag, d) in &prj.devices {
        let mut texts = Vec::new();
        if q.wants(Kind::Part) {
            for r in d.parts.iter() {
                if q.matches(&r.number)? {
                    texts.push((Kind::Part, &r.number));
                }
            }
        }
        if q.wants(Kind::Description) && q.matches(&d.description)? {
            texts.push((Kind::Description, &d.description));
        }
        if texts.is_empty() {
            continue;
        }
        if let Some(at) = scope.device(prj, tag) {
            out.extend(texts.into_iter().map(|(kind, text)| Hit { kind, page: at.map(|a| a.0), item: at.map_or(0, |a| a.1), text: format!("{tag}: {text}") }));
        }
    }
    if q.wants(Kind::Property) && (!q.text.is_empty() || !q.compare.trim().is_empty()) {
        find_properties(prj, q, &scope, &mut out)?;
    }
    Ok(out)
}

/// A hit among what inactive options switch off.
#[derive(Clone, Debug, PartialEq)]
pub struct SwitchedOffHit {
    pub kind: Kind,
    /// The name of its page, which is switched off itself or holds the item.
    pub page: String,
    /// Id of the item; 0 for a page.
    pub item: u64,
    pub text: String,
    pub option: String,
}

/// What matches on the pages and items that inactive options switch off, by the rules of [`find`].
pub fn find_switched_off(prj: &Project, q: &Query) -> Result<Vec<SwitchedOffHit>, String> {
    let mut apart = prj.switched_off_apart();
    // The data of a device that is in effect too is found there.
    let placed: BTreeSet<&str> = prj.pages.iter().flat_map(|pg| &pg.symbols).map(|s| s.tag.as_str()).collect();
    apart.devices.retain(|tag, _| !placed.contains(tag.as_str()));
    let hits = find(&apart, q)?.into_iter();
    Ok(hits.filter_map(|h| {
        let page = &apart.pages[h.page?];
        // A page in effect stands here only for its switched-off items.
        let option = prj.switched_off_by(if h.item == 0 { page.id } else { h.item })?;
        Some(SwitchedOffHit { kind: h.kind, page: page.name.clone(), item: h.item, text: h.text, option: option.name.clone() })
    })
    .collect())
}

/// Replaces the matches in the replaceable texts the query covers (released pages
/// stay as they are). Returns the number of changed texts; a query that cannot be used is an
/// error, and what was replaced before it has to be taken back by the caller.
pub fn replace(prj: &mut Project, q: &Query, with: &str) -> Result<usize, String> {
    check(prj, q)?;
    let scope = Scope::of(prj, q);
    let mut n = 0;
    let mut failed = None;
    let mut swap = |s: &mut String| match q.replace(s, with) {
        Ok(Some(new)) if new != *s => {
            *s = new;
            n += 1;
        }
        Ok(_) => {}
        Err(e) => failed = Some(e),
    };
    // What is in the scope is looked up before anything changes: symbols, pages, devices and cables.
    let on: BTreeSet<u64> = prj.pages.iter().enumerate().filter(|(i, _)| scope.on(*i)).map(|(_, p)| p.id).collect();
    let here: BTreeSet<u64> = prj.pages.iter().enumerate().filter(|(i, _)| scope.page(prj, *i)).map(|(_, p)| p.id).collect();
    let mut outside: BTreeSet<u64> = BTreeSet::new();
    if scope.node.is_some() && q.wants(Kind::FunctionText) {
        for (i, pg) in prj.pages.iter().enumerate().filter(|(i, _)| scope.on(*i)) {
            outside.extend(pg.symbols.iter().filter(|s| !if s.tag.is_empty() { here.contains(&pg.id) } else { scope.tag(prj, Some(i), &s.tag) }).map(|s| s.id));
        }
    }
    let described = q.wants(Kind::Description);
    let devices: BTreeSet<String> = if described { prj.devices.iter().filter(|(tag, d)| !d.description.is_empty() && scope.device(prj, tag).is_some()).map(|(tag, _)| tag.clone()).collect() } else { Default::default() };
    let cables: BTreeSet<String> = if described { prj.cables.iter().filter(|c| !c.description.is_empty() && scope.cable(prj, &c.tag)).map(|c| c.tag.clone()).collect() } else { Default::default() };
    prj.pages.update(|pg| {
        if pg.locked || !on.contains(&pg.id) {
            return;
        }
        if q.wants(Kind::Page) && here.contains(&pg.id) {
            swap(&mut pg.description);
        }
        if q.wants(Kind::FunctionText) {
            pg.symbols.iter_mut().filter(|s| !outside.contains(&s.id)).for_each(|s| swap(&mut s.function_text));
        }
        if q.wants(Kind::Text) && here.contains(&pg.id) {
            pg.texts.iter_mut().for_each(|t| swap(&mut t.text));
        }
    });
    if described {
        prj.devices.update(|tag, d| {
            if devices.contains(tag) {
                swap(&mut d.description);
            }
        });
        prj.cables.iter_mut().filter(|c| cables.contains(&c.tag)).for_each(|c| swap(&mut c.description));
    }
    failed.map_or(Ok(n), Err)
}

#[cfg(test)]
mod tests;
