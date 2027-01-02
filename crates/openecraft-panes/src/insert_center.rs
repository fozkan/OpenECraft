//! The Insert center (EPLAN's *Insert center*): one place to find symbols, macros,
//! devices (parts with function templates) and unplaced functions by a search with
//! `*` / `?` placeholders (also by abbreviations and synonyms, `openecraft_core::keywords`),
//! with favorites and the recently used entries first. No UI
//! code: `app/insert_center_ui.rs` draws it and places what is chosen.

use openecraft_i18n::tr_const;
use openecraft_core::{
    item_number::ItemNumber,
    item_schemes::Node,
    macros::Macro,
    model::{natural_cmp, Project},
    parts::PartsDb,
    symbols::SymbolRef,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Storage key of the favorites and recently used entries.
pub const STORAGE_KEY: &str = "insert_center";

/// At most this many recently used entries are kept.
pub const RECENT: usize = 20;

/// The sections of the pane from top to bottom: the key stored when one is hidden and its title.
pub const SECTIONS: [(&str, &str); 6] = [
    ("favorites", tr_const!("Favorites")),
    ("recent", tr_const!("Recently used")),
    ("symbols", tr_const!("Symbols")),
    ("macros", tr_const!("Macros")),
    ("devices", tr_const!("Devices")),
    ("unplaced", tr_const!("Unplaced")),
];

/// A node of the symbol and macro trees: built-in symbols by the segments of their item
/// numbers (`openecraft_core::item_schemes`), user symbols by their library.
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogNode {
    pub prefix: String,
    pub title: String,
    pub children: Vec<CatalogNode>,
    /// The entries with their item numbers; user symbols and macros without a name have none.
    pub items: Vec<(Option<ItemNumber>, Entry)>,
    pub initially_open: bool,
    /// The entries in the node and below it, without the presets of macros.
    pub count: usize,
}

impl CatalogNode {
    fn new(prefix: String, title: String, children: Vec<CatalogNode>, items: Vec<(Option<ItemNumber>, Entry)>, initially_open: bool) -> CatalogNode {
        let count = items.len() + children.iter().map(|c| c.count).sum::<usize>();
        CatalogNode { prefix, title, children, items, initially_open, count }
    }

    /// Whether it stands for the start of the numbers of shipped symbols: no library, symbol set or macro category.
    pub fn is_symbol_group(&self) -> bool {
        openecraft_core::item_schemes::is_symbol_node(&self.prefix)
    }

    /// A node of the tree of a scheme.
    fn numbered(node: Node<Entry>) -> CatalogNode {
        let children = node.children.into_iter().map(CatalogNode::numbered).collect();
        CatalogNode::new(node.prefix, node.title, children, node.items.into_iter().map(|(n, e)| (Some(n), e)).collect(), node.initially_open)
    }
}

struct CatalogKey {
    symbols: openecraft_core::symlib::Symbols,
    schemes: Vec<openecraft_core::model::numbering_schemes::ItemScheme>,
    parts: Vec<openecraft_core::parts::Part>,
    db: PartsDb,
    query: String,
    lang: openecraft_i18n::Lang,
}

/// The texts of the macros the macro tree is made of, the search and the language.
struct MacroKey {
    macros: Vec<([String; 4], Vec<String>)>,
    order: BTreeMap<String, String>,
    query: String,
    lang: openecraft_i18n::Lang,
}

impl MacroKey {
    fn of(macros: &[&Macro], order: &BTreeMap<String, String>, center: &InsertCenter) -> MacroKey {
        MacroKey { macros: macros.iter().map(|m| ([&m.name, &m.category, &m.description, &m.number].map(Clone::clone), m.value_sets.iter().map(|v| v.name.clone()).collect())).collect(), order: order.clone(), query: center.query.clone(), lang: openecraft_i18n::lang() }
    }

    /// Compared without copies, so a frame that changes nothing allocates nothing.
    fn is_of(&self, macros: &[&Macro], order: &BTreeMap<String, String>, center: &InsertCenter) -> bool {
        self.query == center.query
            && self.order == *order
            && self.lang == openecraft_i18n::lang()
            && self.macros.len() == macros.len()
            && self.macros.iter().zip(macros).all(|((texts, presets), m)| texts.iter().eq([&m.name, &m.category, &m.description, &m.number]) && presets.iter().eq(m.value_sets.iter().map(|v| &v.name)))
    }
}

/// Keep sorting, translations and wildcard matching out of scrolling frames.
#[derive(Default)]
pub struct CatalogCache {
    key: Option<CatalogKey>,
    groups: Arc<Vec<CatalogNode>>,
    macro_key: Option<MacroKey>,
    macros: Option<Arc<CatalogNode>>,
}

impl CatalogCache {
    pub fn get(&mut self, prj: &Project, db: &PartsDb, center: &InsertCenter) -> Arc<Vec<CatalogNode>> {
        let symbols = prj.symbol_table();
        let lang = openecraft_i18n::lang();
        let schemes = openecraft_core::item_numbers::schemes(prj);
        if self.key.as_ref().is_none_or(|key| !key.symbols.same_snapshot(&symbols) || key.schemes != schemes || key.parts != prj.parts || key.db != *db || key.query != center.query || key.lang != lang) {
            self.groups = Arc::new(symbol_tree(prj, db, center));
            self.key = Some(CatalogKey { symbols, schemes, parts: prj.parts.clone(), db: db.clone(), query: center.query.clone(), lang });
        }
        self.groups.clone()
    }

    /// The tree of `macros`, built again when a macro's name, category, description, number or presets,
    /// their order, the search or the language changes.
    pub fn macros(&mut self, macros: &[&Macro], order: &BTreeMap<String, String>, center: &InsertCenter) -> Arc<CatalogNode> {
        if let (Some(key), Some(tree)) = (&self.macro_key, &self.macros) {
            if key.is_of(macros, order, center) {
                return tree.clone();
            }
        }
        let tree = Arc::new(macro_tree(macros, order, center));
        self.macro_key = Some(MacroKey::of(macros, order, center));
        self.macros = Some(tree.clone());
        tree
    }
}

/// The title of a symbol set.
fn set_title(set: &str) -> String {
    use openecraft_core::symbols::Category;
    match set {
        "nfpa" => Category::Nfpa.title().to_string(),
        "gb" => Category::Gb.title().to_string(),
        "gost" => Category::Gost.title().to_string(),
        "jis" => Category::Jis.title().to_string(),
        "ch" => Category::Ch.title().to_string(),
        "single_line" => Category::SingleLine.title().to_string(),
        _ => openecraft_i18n::tr("Standard symbols").to_string(),
    }
}

/// The symbols the search finds: first a node per user library (its symbols with the item
/// numbers they keep, found by them too), then the built-in symbols as the tree of their numbers (trade, area, category),
/// below a node per symbol set when more than one set has symbols to show. A search finds a
/// symbol by its texts, the titles of the nodes it lies in (trade, area, category, symbol set),
/// the title of its symbol category (with the standard it names) and its number (`1.10.20`).
pub fn symbol_tree(prj: &Project, db: &PartsDb, center: &InsertCenter) -> Vec<CatalogNode> {
    use openecraft_core::item_schemes;
    use openecraft_core::symbols::Category;
    use openecraft_i18n::tr;
    let searching = !center.query.trim().is_empty();
    let mut out = Vec::new();
    let user = listed_user_symbols(prj, db);
    let retired = openecraft_core::symlib::retired_keys(prj);
    // The item numbers the project's symbols keep, those that fit the scheme of the project.
    let schemes = openecraft_core::item_numbers::schemes(prj);
    let numbers: std::collections::HashMap<&str, ItemNumber> = prj.symbols.iter().filter(|u| !u.number.is_empty()).filter_map(|u| Some((u.key.as_str(), openecraft_core::item_numbers::parse_stored(&schemes, "symbol", &u.number).ok()?))).collect();
    let mut libraries: Vec<&str> = user.iter().map(|d| d.library).collect();
    libraries.dedup();
    for lib in libraries {
        let title = format!("{}: {lib}", Category::User.title());
        let items: Vec<(Option<ItemNumber>, Entry)> = user
            .iter()
            .filter(|d| d.library == lib)
            .map(|d| (d, numbers.get(d.key).cloned()))
            .filter(|(d, number)| !searching || center.matches_entry(&[d.name, tr(d.name), d.letter, &title], number.as_ref()))
            .map(|(d, number)| (number, Entry::Symbol(d.key.to_string())))
            .collect();
        if !items.is_empty() {
            let initially_open = items.len() <= item_schemes::LARGE_NODE;
            out.push(CatalogNode::new(format!("user:{lib}"), title, Vec::new(), items, initially_open));
        }
    }
    let order = schemes.iter().find(|s| s.kind == "symbol").map(|s| s.order.clone()).unwrap_or_default();
    out.extend(builtin_symbol_tree(center, &prj.symbols, &retired, &order));
    out
}

/// The built-in symbols the search finds but the aliases, as the tree of their numbers of [`symbol_tree`], each followed by the
/// symbols of `copies` that are copies of it ([`UserSymbol::based_on`](openecraft_core::symlib::UserSymbol::based_on)):
/// the symbol editor offers the built-in ones to copy in the same places as the Insert center. The keys `retired` are left out;
/// `order` is the order the user gave the tree (`ItemScheme::order`).
pub fn builtin_symbol_tree(center: &InsertCenter, copies: &[openecraft_core::symlib::UserSymbol], retired: &std::collections::HashSet<&str>, order: &BTreeMap<String, String>) -> Vec<CatalogNode> {
    use openecraft_core::item_schemes::{self, symbol_set, tree};
    use openecraft_core::symbols;
    use openecraft_i18n::tr;
    let searching = !center.query.trim().is_empty();
    let mut out = Vec::new();
    let Some(scheme) = item_schemes::scheme("symbol") else { return out };
    let mut sets: Vec<(&str, Vec<(ItemNumber, Entry)>)> = Vec::new();
    let mut based: std::collections::HashMap<&str, Vec<&openecraft_core::symlib::UserSymbol>> = std::collections::HashMap::new();
    for u in copies.iter().filter(|u| !u.based_on.is_empty() && !retired.contains(u.key.as_str())) {
        based.entry(u.based_on.as_str()).or_default().push(u);
    }
    // The old keys of the national sets and of NFPA are not offered: a project draws the keys of
    // IEC as its standards for symbols do (roadmap 3.32).
    for d in symbols::library().iter().filter(|d| symbols::alias(d.key).is_none() && !retired.contains(d.key)) {
        let own = based.get(d.key).map_or(&[][..], Vec::as_slice);
        let Some(number) = item_schemes::symbol_number(d.key) else { continue };
        let set = symbol_set(d.category);
        if searching {
            // The titles shown above the symbol, and its category's own title with the standard it names.
            let set_title = set_title(set);
            let mut texts = vec![d.name, tr(d.name), d.letter, set_title.as_str(), d.category.title()];
            texts.extend(scheme.titles(number));
            texts.extend(own.iter().map(|u| u.name.as_str()));
            if !center.matches_entry(&texts, Some(number)) {
                continue;
            }
        }
        let items = std::iter::once(d.key).chain(own.iter().map(|u| u.key.as_str())).map(|key| (number.clone(), Entry::Symbol(key.to_string())));
        match sets.iter_mut().find(|(s, _)| *s == set) {
            Some((_, list)) => list.extend(items),
            None => sets.push((set, items.collect())),
        }
    }
    sets.sort_by_key(|(set, _)| item_schemes::SYMBOL_SETS.iter().position(|s| s == set));
    let arranged = |items| {
        let mut root = tree(scheme, items);
        root.arrange(order);
        CatalogNode::numbered(root)
    };
    if let [(_, items)] = sets.as_mut_slice() {
        let root = arranged(std::mem::take(items));
        out.extend(root.children);
        if !root.items.is_empty() {
            out.push(CatalogNode::new("symbols".into(), tr("Symbols").to_string(), Vec::new(), root.items, true));
        }
    } else {
        for (set, items) in sets {
            let root = arranged(items);
            out.push(CatalogNode::new(format!("set:{set}"), set_title(set), root.children, root.items, set == "iec"));
        }
    }
    out
}

/// The macros the search finds, as the tree of their category paths
/// (`openecraft_core::item_numbers::macro_number`); a macro without a name has no number and
/// stays at the top. The presets of a macro follow it: those the search finds, all of them when it finds the macro
/// without them. They are not counted.
pub fn macro_tree(macros: &[&Macro], order: &BTreeMap<String, String>, center: &InsertCenter) -> CatalogNode {
    use openecraft_core::item_numbers::{macro_number, number_of_macro};
    let searching = !center.query.trim().is_empty();
    let mut numbered = Vec::new();
    let mut loose = Vec::new();
    let mut presets = std::collections::HashMap::new();
    let mut own = std::collections::HashMap::new();
    for m in macros {
        let number = macro_number(&m.category, &m.name);
        let shown_number = number_of_macro(m);
        let found = !searching || center.matches_entry(&[&m.name, &m.category, &m.description], shown_number.as_ref());
        let named = m.value_sets.iter().map(|v| v.name.as_str()).filter(|v| !v.trim().is_empty());
        let shown: Vec<&str> = named.filter(|v| found || center.matches_entry(&[&m.name, &m.category, &m.description, v], shown_number.as_ref())).collect();
        if !found && shown.is_empty() {
            continue;
        }
        if !shown.is_empty() {
            presets.insert(m.name.as_str(), shown);
        }
        if shown_number != number {
            own.insert(m.name.as_str(), shown_number);
        }
        let entry = Entry::Macro(m.name.clone());
        match number {
            Some(n) => numbered.push((n, entry)),
            None => loose.push((None, entry)),
        }
    }
    let root = match openecraft_core::item_schemes::scheme("macro") {
        Some(scheme) => {
            let mut root = openecraft_core::item_schemes::tree(scheme, numbered);
            root.arrange(order);
            CatalogNode::numbered(root)
        }
        None => CatalogNode::new(String::new(), String::new(), Vec::new(), numbered.into_iter().map(|(n, e)| (Some(n), e)).collect(), true),
    };
    let mut items = root.items;
    items.extend(loose);
    let mut root = CatalogNode::new(root.prefix, root.title, root.children, items, true);
    if !own.is_empty() {
        show_own_numbers(&mut root, &own);
    }
    if !presets.is_empty() {
        add_presets(&mut root, &presets);
    }
    root
}

/// Shows the macros below `node` with the numbers they keep of their own; their places stay those of their categories.
fn show_own_numbers(node: &mut CatalogNode, own: &std::collections::HashMap<&str, Option<ItemNumber>>) {
    node.children.iter_mut().for_each(|c| show_own_numbers(c, own));
    for (number, entry) in &mut node.items {
        if let Entry::Macro(name) = entry {
            if let Some(n) = own.get(name.as_str()) {
                number.clone_from(n);
            }
        }
    }
}

/// Puts the presets of the macros below `node` behind their macros.
fn add_presets(node: &mut CatalogNode, presets: &std::collections::HashMap<&str, Vec<&str>>) {
    for child in &mut node.children {
        add_presets(child, presets);
    }
    for (number, entry) in std::mem::take(&mut node.items) {
        let of = match &entry {
            Entry::Macro(name) => presets.get(name.as_str()).map(|list| (name.clone(), list)),
            _ => None,
        };
        node.items.push((number, entry));
        if let Some((name, list)) = of {
            node.items.extend(list.iter().map(|preset| (None, Entry::Preset(name.clone(), preset.to_string()))));
        }
    }
}

/// What an entry inserts; its key (`symbol:coil`, `macro:Motor`, `part:3RT2016`, `preset:` with the macro and the
/// preset on a line each) is
/// stored in the favorites and the recent list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Entry {
    Symbol(String),
    Macro(String),
    /// A macro with the values of its preset (macro, preset).
    Preset(String, String),
    Part(String),
}

impl Entry {
    pub fn key(&self) -> String {
        match self {
            Entry::Symbol(k) => format!("symbol:{k}"),
            Entry::Macro(n) => format!("macro:{n}"),
            Entry::Preset(m, p) => format!("preset:{m}\n{p}"),
            Entry::Part(n) => format!("part:{n}"),
        }
    }

    pub fn from_key(key: &str) -> Option<Entry> {
        let (kind, name) = key.split_once(':')?;
        if name.is_empty() {
            return None;
        }
        Some(match kind {
            "symbol" => Entry::Symbol(name.into()),
            "macro" => Entry::Macro(name.into()),
            "preset" => name.split_once('\n').map(|(m, p)| Entry::Preset(m.into(), p.into()))?,
            "part" => Entry::Part(name.into()),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InsertCenter {
    pub favorites: Vec<String>,
    /// Newest first.
    pub recent: Vec<String>,
    /// Tiles instead of a list.
    pub tiles: bool,
    /// The keys of the [`SECTIONS`] not shown.
    pub hidden: BTreeSet<String>,
    /// How many recently used entries are shown (`None`: all [`RECENT`]).
    pub recent_shown: Option<usize>,
    /// After the main function of a device its other functions are placed by the next clicks.
    pub all_functions: bool,
    #[serde(skip)]
    pub query: String,
    #[serde(skip)]
    pub variant_part: Option<String>,
}

/// Whether `all` holds the term of a search: a quoted one as it is written, `*` and `?` in another one are placeholders.
pub fn text_has(term: &openecraft_parts::search::Term, all: &str) -> bool {
    if term.quoted { all.to_lowercase().contains(&term.text.to_lowercase()) } else { crate::commands::wildcard_match(&term.text, all) }
}

impl InsertCenter {
    /// Whether the section with the key is shown while nothing is searched.
    pub fn shows(&self, section: &str) -> bool {
        !self.hidden.contains(section)
    }

    /// How many recently used entries are shown.
    pub fn recent_shown(&self) -> usize {
        self.recent_shown.unwrap_or(RECENT).clamp(1, RECENT)
    }

    /// An entry was inserted: it moves to the front of the recent list.
    pub fn used(&mut self, e: &Entry) {
        let k = e.key();
        self.recent.retain(|r| *r != k);
        self.recent.insert(0, k);
        self.recent.truncate(RECENT);
    }

    pub fn is_favorite(&self, e: &Entry) -> bool {
        self.favorites.contains(&e.key())
    }

    pub fn toggle_favorite(&mut self, e: &Entry) {
        let k = e.key();
        if self.favorites.contains(&k) {
            self.favorites.retain(|f| *f != k);
        } else {
            self.favorites.push(k);
        }
    }

    /// Moves the favorite `key` before the favorite `before` (`None`: to the end) in the
    /// stored list, where the favorites not shown here keep their places; whether the
    /// order changed.
    pub fn move_favorite(&mut self, key: &str, before: Option<&str>) -> bool {
        openecraft_core::model::move_before_by(&mut self.favorites, key, before, |v, k| v.iter().position(|f| f == k).ok_or(())).unwrap_or(false)
    }

    /// Whether the texts of an entry match the search (all words, `*` / `?` placeholders, `AND`, `OR`, `NOT`
    /// and quotes: [`openecraft_parts::search`]);
    /// the abbreviations and synonyms of the texts count too ("RCD", "MCB", "FI").
    pub fn matches(&self, texts: &[&str]) -> bool {
        self.matches_entry(texts, None)
    }

    /// Whether every word of the search matches the texts of an entry ([`Self::matches`]) or its
    /// item number, so that a number and a word (`1.10.20 nc`) find an entry together.
    pub fn matches_entry(&self, texts: &[&str], number: Option<&ItemNumber>) -> bool {
        let mut all = texts.join(" ");
        let keywords = openecraft_core::keywords::keywords(&all);
        all.push(' ');
        all.push_str(&keywords);
        let number = number.map(|n| n.to_string().to_lowercase());
        openecraft_parts::search::Query::parse(&self.query).matches(|t| text_has(t, &all) || (!t.quoted && number.as_deref().is_some_and(|n| number_word(&t.text, n))))
    }

    /// The favorites, then the recent entries, as entries (unknown keys skipped).
    pub fn favorites(&self) -> Vec<Entry> {
        self.favorites.iter().filter_map(|k| Entry::from_key(k)).collect()
    }

    /// The favorites `shown` keeps: those the open project and the libraries resolve; the
    /// Move up / Move down steps go over these only.
    pub fn shown_favorites(&self, shown: impl Fn(&Entry) -> bool) -> Vec<Entry> {
        self.favorites().into_iter().filter(|e| shown(e)).collect()
    }

    pub fn recent(&self) -> Vec<Entry> {
        self.recent.iter().filter_map(|k| Entry::from_key(k)).collect()
    }

    /// Favorites as JSON (exported and imported in the Insert center).
    pub fn favorites_json(&self) -> String {
        serde_json::to_string_pretty(&self.favorites).unwrap_or_default()
    }

    /// Adds the favorites of an exported file; returns how many were new.
    pub fn import_favorites(&mut self, text: &str) -> Result<usize, String> {
        let list: Vec<String> = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut n = 0;
        for k in list.into_iter().filter(|k| Entry::from_key(k).is_some()) {
            if !self.favorites.contains(&k) {
                self.favorites.push(k);
                n += 1;
            }
        }
        Ok(n)
    }
}

/// Whether a word of the search matches an item number (in lower case): only a word with a dot,
/// as a digit alone (`3`) would find a whole trade; the start of the number in whole segments
/// (`1.10.20`, not `1.1`; a dot at the end while typing is fine), ignoring case, or with `*` /
/// `?` placeholders (`1.?0.20`).
fn number_word(word: &str, number: &str) -> bool {
    if !word.contains('.') {
        return false;
    }
    let word = word.to_lowercase();
    let start = word.trim_end_matches('.');
    let prefix = !start.is_empty() && (number == start || number.strip_prefix(start).is_some_and(|rest| rest.starts_with('.')));
    prefix || (word.contains(['*', '?']) && crate::commands::wildcard_match(&word, number))
}

/// Registered symbols of the project symbol library but the retired ones, sorted by library and name.
pub fn listed_user_symbols(prj: &Project, db: &PartsDb) -> Vec<SymbolRef> {
    // Place catalog cards from their single device entry. Loose EMA symbols remain available.
    let represented: std::collections::HashSet<&str> = prj
        .parts
        .iter()
        .chain(db.summaries())
        .filter(|p| p.eplan_variants.iter().any(|v| !v["symbol"]["plc_channel"].is_null()))
        .flat_map(|p| &p.eplan_variants)
        .filter_map(|v| v["symbol"]["key"].as_str())
        .collect();
    // One in place of a shipped symbol is listed at that one's key.
    let symbols: Vec<_> = prj.own_symbols().into_iter().filter(|s| !s.retired && s.key.starts_with(openecraft_core::symlib::PREFIX)).collect();
    let mut families = std::collections::BTreeMap::new();
    for sym in symbols.iter().filter(|s| !represented.contains(s.key.as_str())) {
        if let Some(c) = &sym.plc_channel {
            let first = families.entry(c.family.as_str()).or_insert((c.index, &sym.key));
            if c.index < first.0 {
                *first = (c.index, &sym.key);
            }
        }
    }
    let mut v: Vec<SymbolRef> = symbols
        .iter()
        .filter(|s| {
            if represented.contains(s.key.as_str()) {
                return false;
            }
            let family = s.key.strip_prefix("user:ema:").and_then(|k| k.rsplit_once(':')).and_then(|(k, _)| k.rsplit_once(':')).map(|(f, _)| f);
            family.and_then(|f| families.get(f)).is_none_or(|(_, first)| *first == &s.key)
        })
        .filter_map(|u| prj.symbol(&u.key))
        .collect();
    // In a library the manual order of the symbols (2.15), else by name.
    let own: std::collections::HashMap<&str, &openecraft_core::symlib::UserSymbol> = symbols.iter().map(|s| (s.key.as_str(), *s)).collect();
    v.sort_by(|a, b| {
        let order = match (own.get(a.key), own.get(b.key)) {
            (Some(x), Some(y)) => openecraft_core::symlib::order_cmp(x, y),
            _ => natural_cmp(a.name, b.name),
        };
        a.library.cmp(b.library).then(order)
    });
    v
}

#[cfg(test)]
mod tests;
