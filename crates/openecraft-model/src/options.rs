//! Project options: model content (pages, symbols, wires, texts, graphics …) that
//! belongs to an option is only part of the project while the option is active. The content of an
//! inactive option stays with its page (decision D-AG05), beside the lists of what is in effect:
//! drawing, evaluation, reports and exports read those lists and leave it out without a test of
//! their own; activating the option puts it back where it was. [`settle`] is the one filter that
//! says what is in effect. Whoever renames, renumbers or stores content asks for the switched-off
//! one too ([`Project::switched_off`], [`Project::whole_pages`]); a conventions test lists who may.
//! An option may follow a condition on the configurator options.

use openecraft_base::error_kind::{coded, ErrorKind};
use openecraft_i18n::{tr, tr_fmt};
use crate::model::released::Refusal;
use crate::model::*;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
pub use crate::model::options::{Item, ModelOption, ModelOptions, Parked, SwitchedOff};

impl Default for ModelOption {
    fn default() -> Self {
        ModelOption { name: String::new(), group: String::new(), description: String::new(), condition: String::new(), active: true, members: BTreeSet::new(), sections: BTreeMap::new() }
    }
}

impl ModelOption {
    /// The section the member `id` is in.
    pub fn section_of(&self, id: u64) -> Option<&str> {
        self.sections.iter().find(|(_, ids)| ids.contains(&id)).map(|(name, _)| name.as_str())
    }

    /// Leaves only the members `keep` takes, in the sections too. Returns how many went.
    pub fn retain(&mut self, keep: impl Fn(u64) -> bool) -> usize {
        let had = self.members.len();
        self.members.retain(|id| keep(*id));
        self.sections.retain(|_, ids| {
            ids.retain(|id| keep(*id));
            !ids.is_empty()
        });
        had - self.members.len()
    }

    /// Takes the members of `from` over under the ids `new` gives them (none: left out), each in its section.
    pub fn take_members(&mut self, from: &ModelOption, new: impl Fn(u64) -> Option<u64>) {
        for (id, to) in from.members.iter().filter_map(|id| Some((*id, new(*id)?))) {
            self.members.insert(to);
            if let (Some(section), None) = (from.section_of(id), self.section_of(to)) {
                self.sections.entry(section.into()).or_default().insert(to);
            }
        }
    }

    /// Moves the members among `ids` into the section `section`, or out of theirs (empty).
    fn put_in_section(&mut self, ids: &BTreeSet<u64>, section: &str) {
        self.sections.retain(|_, held| {
            held.retain(|id| !ids.contains(id));
            !held.is_empty()
        });
        let ids: BTreeSet<u64> = ids.intersection(&self.members).copied().collect();
        if !section.is_empty() && !ids.is_empty() {
            self.sections.entry(section.into()).or_default().extend(ids);
        }
    }
}

impl Item {
    pub fn id(&self) -> u64 {
        match self {
            Item::Page(x) => x.id,
            Item::Symbol(x) => x.id,
            Item::Wire(x) => x.id,
            Item::Text(x) => x.id,
            Item::Shape(x) => x.id,
            Item::Dimension(x) => x.id,
            Item::Image(x) => x.id,
            Item::ConnDef(x) => x.id,
            Item::CableDef(x) => x.id,
            Item::Junction(x) => x.id,
            Item::StructureBox(x) => x.id,
            Item::MacroBox(x) => x.id,
            Item::RefDrawing(x) => x.id,
        }
    }

    /// Its kind, as the commands name it.
    pub fn kind(&self) -> &'static str {
        match self {
            Item::Page(_) => "page",
            Item::Symbol(_) => "symbol",
            Item::Wire(_) => "wire",
            Item::Text(_) => "text",
            Item::Shape(_) => "shape",
            Item::Dimension(_) => "dimension",
            Item::Image(_) => "image",
            Item::ConnDef(_) => "conn_def",
            Item::CableDef(_) => "cable_def",
            Item::Junction(_) => "junction",
            Item::StructureBox(_) => "structure_box",
            Item::MacroBox(_) => "macro_box",
            Item::RefDrawing(_) => "ref_drawing",
        }
    }

    /// The symbol, or the symbols in effect on the page.
    pub fn symbols(&self) -> &[SymbolInst] {
        match self {
            Item::Symbol(s) => std::slice::from_ref(&**s),
            Item::Page(pg) => &pg.symbols,
            _ => &[],
        }
    }

    pub fn symbols_mut(&mut self) -> &mut [SymbolInst] {
        match self {
            Item::Symbol(s) => std::slice::from_mut(&mut **s),
            Item::Page(pg) => &mut pg.symbols,
            _ => &mut [],
        }
    }

    /// The structure identifiers a structure box gives.
    pub fn structure(&self) -> Option<&structure::Dt> {
        match self {
            Item::StructureBox(b) => Some(&b.structure),
            _ => None,
        }
    }

    pub fn structure_mut(&mut self) -> Option<&mut structure::Dt> {
        match self {
            Item::StructureBox(b) => Some(&mut b.structure),
            _ => None,
        }
    }

    /// Is among `off`, the members of options. A point placed for the number of a
    /// wire goes with its wire, the box of a placed macro with what the macro placed.
    pub fn is_in(&self, off: &BTreeSet<u64>) -> bool {
        let placed = matches!(self, Item::MacroBox(b) if b.items.iter().any(|id| off.contains(id)));
        placed || off.contains(&self.id()) || self.numbered_line().is_some_and(|line| off.contains(&line))
    }

    /// The wire of a point placed for its number.
    fn numbered_line(&self) -> Option<u64> {
        match self {
            Item::ConnDef(c) if c.hidden => Some(c.line),
            _ => None,
        }
    }
}

impl ModelOptions {
    pub fn is_empty(&self) -> bool {
        self.options.is_empty() && self.switched_off_pages.is_empty() && self.lost.is_empty() && self.unplaced.is_empty()
    }

    pub fn get(&self, name: &str) -> Option<&ModelOption> {
        self.options.iter().find(|o| o.name == name)
    }

    /// Option an object (page or page item) belongs to.
    pub fn option_of(&self, id: u64) -> Option<&ModelOption> {
        self.options.iter().find(|o| o.members.contains(&id))
    }

    /// Takes content over that is on no page yet, as files of older versions held it in its option:
    /// [`settle`] puts it on its pages.
    pub fn hold(&mut self, content: Vec<Parked>) {
        for p in content {
            if matches!(p.item, Item::Page(_)) { &mut self.switched_off_pages } else { &mut self.lost }.push(p);
        }
    }

    /// The members of the inactive options.
    pub fn switched_off_members(&self) -> BTreeSet<u64> {
        self.options.iter().filter(|o| !o.active).flat_map(|o| o.members.iter().copied()).collect()
    }

    /// Everything held on no page in effect: switched-off pages, lost content and unplaced functions.
    fn off_pages(&self) -> impl Iterator<Item = &Parked> {
        self.switched_off_pages.iter().chain(&self.lost).chain(&self.unplaced)
    }

    /// [`Self::off_pages`] to change it.
    pub(crate) fn off_pages_mut(&mut self) -> impl Iterator<Item = &mut Parked> {
        self.switched_off_pages.iter_mut().chain(&mut self.lost).chain(&mut self.unplaced)
    }

    /// The items of [`switched_off_in`] that no page of the project holds.
    pub(crate) fn held_items(&self) -> impl Iterator<Item = &Item> {
        let held = || self.off_pages().map(|p| &p.item);
        let on_pages = held().filter_map(|item| if let Item::Page(pg) = item { Some(&pg.switched_off) } else { None });
        held().chain(on_pages.flatten().map(|s| &s.item))
    }

    /// The structure identifiers of the structure boxes that are on no page.
    pub(crate) fn lost_structures(&self) -> impl Iterator<Item = &structure::Dt> {
        self.lost.iter().filter_map(|p| p.item.structure())
    }

    pub(crate) fn lost_structures_mut(&mut self) -> impl Iterator<Item = &mut structure::Dt> {
        self.lost.iter_mut().filter_map(|p| p.item.structure_mut())
    }

    /// The switched-off pages and those among the lost content.
    pub fn switched_off_pages_mut(&mut self) -> impl Iterator<Item = &mut Page> {
        self.switched_off_pages.iter_mut().chain(&mut self.lost).filter_map(|p| match &mut p.item {
            Item::Page(pg) => Some(&mut **pg),
            _ => None,
        })
    }
}

/// The content of `pages` and `options` that is not in effect: the switched-off pages, the lost
/// content, the unplaced functions and the switched-off items of every page. A page stands for what is in effect on it.
pub(crate) fn switched_off_in<'a>(pages: &'a PageList, options: &'a ModelOptions) -> impl Iterator<Item = &'a Item> {
    let held = || options.off_pages().map(|p| &p.item);
    let of_pages = held().filter_map(|item| match item {
        Item::Page(pg) => Some(&**pg),
        _ => None,
    });
    held().chain(pages.iter().chain(of_pages).flat_map(|pg| &pg.switched_off).map(|s| &s.item))
}

impl Page {
    /// The items of the page that belong to inactive options: not in effect, so no reader of the
    /// page finds them in its lists.
    pub fn switched_off_items(&self) -> &[SwitchedOff] {
        &self.switched_off
    }

    /// Leaves the switched-off items out of a copy of the page to compare it with.
    pub fn leave_switched_off_out(&mut self) {
        self.switched_off.clear();
    }

    /// The page with its switched-off items in its lists and nothing else on it: what a view draws beside
    /// the page. An export never asks for it.
    pub fn switched_off_alone(&self) -> Page {
        let mut pg = self.clone();
        pg.symbols.clear();
        pg.wires.clear();
        pg.texts.clear();
        pg.conn_defs.clear();
        pg.cable_defs.clear();
        pg.junctions.clear();
        pg.structure_boxes.clear();
        pg.regions.clear();
        pg.macro_boxes.clear();
        pg.graphics_mut().shapes_mut().clear();
        pg.graphics_mut().dimensions_mut().clear();
        pg.graphics_mut().images_mut().clear();
        pg.graphics_mut().ref_drawings_mut().clear();
        settle_page(&mut pg, &BTreeSet::new());
        pg
    }

    /// Puts the switched-off items of the page in effect, as on a copy that is worked on whole; [`settle`]
    /// switches them off again.
    pub fn switch_all_on(&mut self) {
        settle_page(self, &BTreeSet::new());
    }

    /// Makes the switched-off items of the page those of `other`.
    pub fn take_switched_off_items(&mut self, other: &Page) {
        self.switched_off.clone_from(&other.switched_off);
    }

    /// Fits a page of another project to `options`: what they switch off is off, what they switch on is in
    /// effect, and switched-off items they do not name or `keep` refuses stay behind.
    pub fn fit_switched_off(&mut self, options: &ModelOptions, keep: impl Fn(&Item) -> bool) {
        let named: BTreeSet<u64> = options.options.iter().flat_map(|o| o.members.iter().copied()).collect();
        self.switched_off.retain(|s| s.item.is_in(&named));
        settle_page(self, &options.switched_off_members());
        self.switched_off.retain(|s| keep(&s.item));
    }
}

impl Project {
    /// All content that is not in effect: because its option is inactive, lost content and the unplaced functions
    /// ([`Self::unplaced_functions`]) included. A page
    /// stands for what is in effect on it; its switched-off items come by themselves.
    pub fn switched_off(&self) -> impl Iterator<Item = &Item> {
        switched_off_in(&self.pages, &self.model_options)
    }

    /// [`Self::switched_off`] to change it.
    pub fn each_switched_off_mut(&mut self, f: &mut dyn FnMut(&mut Item)) {
        for p in self.model_options.off_pages_mut() {
            f(&mut p.item);
        }
        for s in self.whole_pages_mut_if(|pg| !pg.switched_off.is_empty()).flat_map(|pg| &mut pg.switched_off) {
            f(&mut s.item);
        }
    }

    /// The pages of the project and the switched-off ones.
    pub fn whole_pages(&self) -> impl Iterator<Item = &Page> {
        let held = self.model_options.switched_off_pages.iter().chain(&self.model_options.lost);
        self.pages.iter().chain(held.filter_map(|p| match &p.item {
            Item::Page(pg) => Some(&**pg),
            _ => None,
        }))
    }

    /// [`Self::whole_pages`] to change them.
    pub fn whole_pages_mut(&mut self) -> impl Iterator<Item = &mut Page> {
        self.pages.iter_mut().chain(self.model_options.switched_off_pages_mut())
    }

    /// The ids of the pages, those switched off too, whose content can be changed ([`Self::page_editable`]).
    pub fn editable_pages(&self) -> HashSet<u64> {
        self.whole_pages().filter(|pg| self.page_editable(pg)).map(|pg| pg.id).collect()
    }

    /// The pages of [`Self::whole_pages_mut`] that `is` picks: the others are not copied where they are shared.
    pub fn whole_pages_mut_if<'a>(&'a mut self, is: impl Fn(&Page) -> bool + Copy + 'a) -> impl Iterator<Item = &'a mut Page> {
        self.pages.iter_mut().filter(move |pg| is(pg)).chain(self.model_options.switched_off_pages_mut().filter(move |pg| is(pg)))
    }

    /// The switched-off pages with the place each has in the list of pages (it stands before the page of
    /// that index), in the order of the list.
    pub fn switched_off_places(&self) -> Vec<(usize, &Page)> {
        if self.model_options.switched_off_pages.is_empty() {
            return Vec::new();
        }
        let rank: HashMap<u64, usize> = page_order(self, []).into_iter().enumerate().map(|(i, id)| (id, i)).collect();
        let mut out: Vec<(usize, usize, &Page)> = Vec::new();
        for p in &self.model_options.switched_off_pages {
            let Item::Page(pg) = &p.item else { continue };
            // A file of an older version names only the page before it.
            match rank.get(&pg.id) {
                Some(me) => out.push((self.pages.iter().rposition(|x| rank[&x.id] < *me).map_or(0, |i| i + 1), *me, pg)),
                None => out.push((page_at(self, p, &[]), usize::MAX, pg)),
            }
        }
        out.sort_by_key(|(at, rank, _)| (*at, *rank));
        out.into_iter().map(|(at, _, pg)| (at, pg)).collect()
    }

    /// The switched-off page `id` alone in a project like this one, in effect with what is on it, for a
    /// view that shows it. What belongs to other inactive options stays switched off.
    pub fn switched_off_page_alone(&self, id: u64) -> Option<Project> {
        let mut page = self.model_options.switched_off_pages.iter().find_map(|p| match &p.item {
            Item::Page(pg) if pg.id == id => Some((**pg).clone()),
            _ => None,
        })?;
        settle_page(&mut page, &self.model_options.switched_off_members());
        let mut out = self.without_pages();
        out.drop_switched_off_pages();
        out.revisions.clear();
        out.pages.push(page);
        Some(out)
    }

    /// The inactive option that switches the object `id` off: its own, or that of its page.
    pub fn switched_off_by(&self, id: u64) -> Option<&ModelOption> {
        let inactive = |item: &Item| self.model_options.options.iter().find(|o| !o.active && item.is_in(&o.members));
        let own = self.whole_pages().flat_map(|pg| &pg.switched_off).find(|s| s.item.id() == id);
        own.and_then(|s| inactive(&s.item)).or_else(|| {
            self.model_options.switched_off_pages.iter().find(|p| p.item.id() == id || matches!(&p.item, Item::Page(pg) if item_ids(pg).contains(&id))).and_then(|p| inactive(&p.item))
        })
    }

    /// Every symbol of the project, those of inactive options too, to change it.
    pub fn each_symbol_mut(&mut self, f: &mut dyn FnMut(&mut SymbolInst)) {
        self.pages.update(|pg| pg.symbols.iter_mut().for_each(&mut *f));
        self.model_options.switched_off_pages_mut().flat_map(|pg| &mut pg.symbols).for_each(&mut *f);
        self.each_switched_off_mut(&mut |item| {
            if let Item::Symbol(s) = item {
                f(s);
            }
        });
    }

    /// Every cable definition line of the project, also on switched-off pages and switched off itself.
    pub fn each_cable_def_mut(&mut self, f: &mut dyn FnMut(&mut CableDef)) {
        self.whole_pages_mut_if(|pg| !pg.cable_defs.is_empty()).flat_map(|pg| &mut pg.cable_defs).for_each(&mut *f);
        self.each_switched_off_mut(&mut |item| {
            if let Item::CableDef(c) = item {
                f(c);
            }
        });
    }

    /// The project with the content of all options on its pages, to tell what something is still used by.
    /// Lost items are on a page of their own. The project itself when nothing is switched off.
    pub fn whole_project(&self) -> Cow<'_, Project> {
        if !self.holds_switched_off() {
            return Cow::Borrowed(self);
        }
        let mut lost = Page::new(0, "", "", PageKind::Schematic);
        let items = self.lost_content().map(|(item, _)| item).chain(self.model_options.unplaced.iter().map(|p| &p.item));
        lost.switched_off = items.filter(|item| !matches!(item, Item::Page(_))).map(|item| SwitchedOff { index: 0, item: item.clone() }).collect();
        let mut out = self.without_pages();
        out.drop_switched_off_pages();
        out.pages = self.whole_pages().cloned().chain(std::iter::once(lost)).collect();
        for pg in &mut out.pages {
            settle_page(pg, &BTreeSet::new());
        }
        Cow::Owned(out)
    }

    /// The ids of all content that is not in effect.
    pub fn switched_off_ids(&self) -> Vec<u64> {
        let mut ids = Vec::new();
        for item in self.switched_off() {
            ids.push(item.id());
            if let Item::Page(pg) = item {
                ids.extend(item_ids(pg));
            }
        }
        ids
    }

    pub(crate) fn holds_switched_off(&self) -> bool {
        self.switched_off().next().is_some()
    }

    /// Switches every option on; the names of those that were off.
    pub fn switch_all_options_on(&mut self) -> Vec<String> {
        let mut off = Vec::new();
        for o in self.model_options.options.iter_mut().filter(|o| !o.active) {
            o.active = true;
            off.push(o.name.clone());
        }
        settle(self);
        off
    }

    /// Runs `f` with the content of all options in effect, each object at its place: for a change of whole
    /// pages, which then need not look for switched-off content. The options are switched back after it.
    pub fn with_all_options<R>(&mut self, f: impl FnOnce(&mut Project) -> R) -> R {
        let off = self.switch_all_options_on();
        let out = f(self);
        self.model_options.options.iter_mut().filter(|o| off.contains(&o.name)).for_each(|o| o.active = false);
        settle(self);
        out
    }

    /// What inactive options switch off, in effect on copies of its pages alone in a project like this one,
    /// to look for something in it. Lost content is not among it.
    pub fn switched_off_apart(&self) -> Project {
        let mut out = self.without_pages();
        out.drop_switched_off_pages();
        out.pages = self.pages.iter().filter(|pg| !pg.switched_off.is_empty()).map(Page::switched_off_alone).collect();
        for (_, pg) in self.switched_off_places() {
            let mut pg = pg.clone();
            pg.switch_all_on();
            out.pages.push(pg);
        }
        out
    }

    /// The pages and page items that belong to an option, by id: the kind and the page (none: kept without one).
    pub fn option_content<'a>(&'a self) -> BTreeMap<u64, (&'static str, Option<&'a Page>)> {
        let members: BTreeSet<u64> = self.model_options.options.iter().flat_map(|o| o.members.iter().copied()).collect();
        let mut out = BTreeMap::new();
        let mut add = |id: u64, kind: &'static str, page: Option<&'a Page>| {
            if members.contains(&id) {
                out.insert(id, (kind, page));
            }
        };
        for pg in self.whole_pages() {
            let page = Some(pg);
            add(pg.id, "page", page);
            pg.symbols.iter().for_each(|x| add(x.id, "symbol", page));
            pg.wires.iter().for_each(|x| add(x.id, "wire", page));
            pg.texts.iter().for_each(|x| add(x.id, "text", page));
            // The drawing of a page on disk is read only for what an option names in it.
            if pg.drawn_ids().iter().any(|id| members.contains(id)) {
                let g = pg.graphics();
                g.shapes().iter().for_each(|x| add(x.id, "shape", page));
                g.dimensions().iter().for_each(|x| add(x.id, "dimension", page));
                g.images().iter().for_each(|x| add(x.id, "image", page));
                g.ref_drawings().iter().for_each(|x| add(x.id, "ref_drawing", page));
            }
            pg.conn_defs.iter().for_each(|x| add(x.id, "conn_def", page));
            pg.cable_defs.iter().for_each(|x| add(x.id, "cable_def", page));
            pg.junctions.iter().for_each(|x| add(x.id, "junction", page));
            pg.structure_boxes.iter().for_each(|x| add(x.id, "structure_box", page));
            pg.switched_off.iter().for_each(|s| add(s.item.id(), s.item.kind(), page));
        }
        self.model_options.lost.iter().for_each(|p| add(p.item.id(), p.item.kind(), None));
        out
    }

    /// Content of options that is on no page, with the id of the page it was on (0: the project
    /// holds another state of the object).
    pub fn lost_content(&self) -> impl Iterator<Item = (&Item, u64)> {
        self.model_options.lost.iter().map(|p| (&p.item, p.page))
    }

    /// The functions of devices that no page draws, in the order they were put there. Each keeps its hidden id, tag,
    /// text, connection points and values, so that it is the same function when it is placed (again).
    pub fn unplaced_functions(&self) -> impl Iterator<Item = &SymbolInst> {
        self.model_options.unplaced.iter().flat_map(|p| p.item.symbols())
    }

    /// The function at place `index` of [`Project::unplaced_functions`]: each is an entry of its own.
    pub fn unplaced_function_at(&self, index: usize) -> Option<&SymbolInst> {
        self.model_options.unplaced.get(index)?.item.symbols().iter().next()
    }

    /// Keeps the function `s`, which is on no page, unplaced; `page`: the page it was on (0: none).
    pub fn keep_unplaced(&mut self, s: SymbolInst, page: u64) {
        self.model_options.unplaced.push(Parked { page, index: 0, item: Item::Symbol(Box::new(s)), order: Vec::new() });
    }

    /// Takes the unplaced function `id` out, to place it or to drop it.
    pub fn take_unplaced(&mut self, id: u64) -> Option<SymbolInst> {
        let at = self.model_options.unplaced.iter().position(|p| p.item.id() == id)?;
        match self.model_options.unplaced.remove(at).item {
            Item::Symbol(s) => Some(*s),
            _ => None,
        }
    }

    /// The unplaced function `id`, to change it.
    pub fn unplaced_function_mut(&mut self, id: u64) -> Option<&mut SymbolInst> {
        self.model_options.unplaced.iter_mut().flat_map(|p| p.item.symbols_mut()).find(|s| s.id == id)
    }

    /// Leaves the switched-off pages, the lost content and the unplaced functions out of a copy that takes only some
    /// pages along.
    pub fn drop_switched_off_pages(&mut self) {
        self.model_options.switched_off_pages.clear();
        self.model_options.lost.clear();
        self.model_options.unplaced.clear();
    }
}

/// Ids of a page's items (not the page itself); the drawn ones of a page on disk without
/// loading it ([`Page::drawn_ids`]).
pub fn item_ids(pg: &Page) -> Vec<u64> {
    let mut ids: Vec<u64> = pg.symbols.iter().map(|x| x.id).collect();
    ids.extend(pg.wires.iter().map(|x| x.id));
    ids.extend(pg.texts.iter().map(|x| x.id));
    ids.extend(pg.drawn_ids());
    ids.extend(pg.conn_defs.iter().map(|x| x.id));
    ids.extend(pg.cable_defs.iter().map(|x| x.id));
    ids.extend(pg.junctions.iter().map(|x| x.id));
    ids.extend(pg.structure_boxes.iter().map(|x| x.id));
    ids.extend(pg.regions.iter().map(|x| x.id));
    ids
}

/// Hands the id of every item of a page to `f`, in the order of [`item_ids`]: the one walk of
/// those that give items new ids (the repair of duplicate ids, a page taken from another
/// project, an inserted subproject).
pub fn item_ids_mut(pg: &mut Page, mut f: impl FnMut(&mut u64)) {
    pg.symbols.iter_mut().for_each(|x| f(&mut x.id));
    let mut wires = std::collections::HashMap::new();
    pg.wires.iter_mut().for_each(|x| {
        let old = x.id;
        f(&mut x.id);
        wires.entry(old).or_insert(x.id);
    });
    // Definition points stay bound to their lines.
    pg.conn_defs.iter_mut().for_each(|c| c.line = wires.get(&c.line).copied().unwrap_or(c.line));
    pg.texts.iter_mut().for_each(|x| f(&mut x.id));
    // The drawn ids are read first (`Page::drawn_ids`, in this order): the drawing is taken for
    // the edit only when one of them changes, so that a page on disk is not loaded for nothing.
    let drawn = pg.drawn_ids();
    let mut changed = drawn.clone();
    changed.iter_mut().for_each(&mut f);
    if changed != drawn {
        pg.graphics_mut();
        // A file another program changed since the open holds other ids than its summary:
        // they are given to `f` as they are.
        let same = pg.drawn_ids() == drawn;
        let mut ids = changed.into_iter().filter(|_| same);
        let mut next = |id: &mut u64| match ids.next() {
            Some(new) => *id = new,
            None => f(id),
        };
        pg.graphics_mut().shapes_mut().iter_mut().for_each(|x| next(&mut x.id));
        pg.graphics_mut().dimensions_mut().iter_mut().for_each(|x| next(&mut x.id));
        pg.graphics_mut().images_mut().iter_mut().for_each(|x| next(&mut x.id));
        pg.graphics_mut().ref_drawings_mut().iter_mut().for_each(|x| next(&mut x.id));
    }
    pg.conn_defs.iter_mut().for_each(|x| f(&mut x.id));
    pg.cable_defs.iter_mut().for_each(|x| f(&mut x.id));
    pg.junctions.iter_mut().for_each(|x| f(&mut x.id));
    pg.structure_boxes.iter_mut().for_each(|x| f(&mut x.id));
    pg.regions.iter_mut().for_each(|x| f(&mut x.id));
}

fn option_mut<'a>(prj: &'a mut Project, name: &str) -> Result<&'a mut ModelOption, String> {
    prj.model_options.options.iter_mut().find(|o| o.name == name).ok_or_else(|| tr_fmt!("No option {}", name))
}

fn check_condition(prj: &Project, condition: &str) -> Result<(), String> {
    if !condition.trim().is_empty() {
        prj.configuration.holds(condition)?;
    }
    Ok(())
}

/// Adds an option or changes its description and condition.
pub fn define(prj: &mut Project, name: &str, description: &str, condition: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(tr("The option needs a name").into());
    }
    check_condition(prj, condition)?;
    match prj.model_options.options.iter_mut().find(|o| o.name == name) {
        Some(o) => {
            o.description = description.into();
            o.condition = condition.trim().into();
        }
        None => prj.model_options.options.push(ModelOption { name: name.into(), description: description.into(), condition: condition.trim().into(), ..Default::default() }),
    }
    Ok(())
}

/// Puts the option `name` into the group `group`, or out of its group (empty).
pub fn set_group(prj: &mut Project, name: &str, group: &str) -> Result<(), String> {
    option_mut(prj, name)?.group = group.trim().into();
    Ok(())
}

/// The other active options of the group of the option `name`: those that are switched off when it is switched on.
pub fn rivals(prj: &Project, name: &str) -> Vec<String> {
    let all = &prj.model_options.options;
    let group = prj.model_options.get(name).map_or("", |o| &o.group);
    all.iter().filter(|o| !group.is_empty() && o.group == group && o.active && o.name != name).map(|o| o.name.clone()).collect()
}

/// The groups with several active options, each with their names: an earlier version, a merge or a copy from another
/// project can leave them so.
pub fn crowded_groups(prj: &Project) -> Vec<(&str, Vec<&str>)> {
    let mut groups: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for o in prj.model_options.options.iter().filter(|o| o.active && !o.group.is_empty()) {
        groups.entry(&o.group).or_default().push(&o.name);
    }
    groups.into_iter().filter(|(_, names)| names.len() > 1).collect()
}

/// Removes an option; its content is put back and stays in the project.
pub fn remove(prj: &mut Project, name: &str) -> Result<(), String> {
    set_active(prj, name, true)?;
    prj.model_options.options.retain(|o| o.name != name);
    Ok(())
}

/// Why the switched-off content of the pages that `goes` picks cannot be deleted: one of them is released.
fn content_released(prj: &Project, goes: impl Fn(&Page) -> bool) -> Option<String> {
    let mut refusal = Refusal::of(prj, prj.pages.iter().filter(|pg| goes(pg)).map(|pg| pg.id));
    // Switched-off pages: the release guard does not see them, and no next revision unlocks them.
    let mut released = None;
    for pg in prj.whole_pages().skip(prj.pages.len()).filter(|pg| pg.locked && goes(pg)) {
        match prj.subproject_holding(pg.id) {
            Some(sub) => refusal.held.push((pg.name.clone(), sub.to_string())),
            None => _ = released.get_or_insert_with(|| coded(ErrorKind::Locked, tr_fmt!("Page {} is released: it cannot be changed", pg.name))),
        }
    }
    if refusal.held.is_empty() && released.is_some() {
        return released;
    }
    (!refusal.is_empty()).then(|| refusal.refuse())
}

/// Removes the inactive option `name` and deletes its content, on its pages, on no page and lost. The box of a
/// macro stays with what is not deleted of it. Refused while the option is active, and when a released page would
/// lose something. Returns how many objects are gone, a page with what is on it as one.
pub fn remove_with_content(prj: &mut Project, name: &str) -> Result<usize, String> {
    let o = prj.model_options.get(name).ok_or_else(|| tr_fmt!("No option {}", name))?;
    if o.active {
        return Err(tr_fmt!("Switch the option {} off first: only the content of a switched-off option is deleted with it", name));
    }
    let members = o.members.clone();
    let goes = |pg: &Page| members.contains(&pg.id) || pg.switched_off.iter().any(|s| s.item.is_in(&members));
    if let Some(refused) = content_released(prj, goes) {
        return Err(refused);
    }
    // What stays: a box that names nothing of it goes, also when it still names objects deleted before.
    let held = prj.switched_off().map(Item::id);
    let stays: HashSet<u64> = prj.whole_pages().flat_map(item_ids).chain(held).filter(|id| !members.contains(id)).collect();
    let mut gone: BTreeSet<u64> = BTreeSet::new();
    let mut take = |item: &mut Item| {
        if !item.is_in(&members) {
            return false;
        }
        if let Item::MacroBox(b) = item {
            if !members.contains(&b.id) && b.items.iter().any(|id| stays.contains(id)) {
                b.items.retain(|id| !members.contains(id));
                return false;
            }
        } else if item.numbered_line().is_none() {
            gone.insert(item.id());
        }
        true
    };
    // What other options hold on a deleted page goes with it.
    let mut with_pages: BTreeSet<u64> = BTreeSet::new();
    let mut held = |p: &mut Parked| {
        let taken = take(&mut p.item);
        if let (true, Item::Page(pg)) = (taken, &p.item) {
            with_pages.extend(item_ids(pg));
            with_pages.extend(pg.switched_off.iter().map(|s| s.item.id()));
        }
        !taken
    };
    prj.model_options.switched_off_pages.retain_mut(&mut held);
    prj.model_options.lost.retain_mut(&mut held);
    for pg in prj.whole_pages_mut_if(goes) {
        pg.switched_off.retain_mut(|s| !take(&mut s.item));
    }
    prj.model_options.options.retain(|o| o.name != name);
    for o in &mut prj.model_options.options {
        o.retain(|id| !with_pages.contains(&id));
    }
    settle(prj);
    Ok(gone.len())
}

/// Makes pages or page items content of an option (each belongs to one option at
/// most). Content of an inactive option is taken out at once. Returns the number of
/// objects assigned.
pub fn assign(prj: &mut Project, name: &str, ids: &[u64]) -> Result<usize, String> {
    let target = prj.model_options.get(name).ok_or_else(|| tr_fmt!("No option {}", name))?;
    let active = target.active;
    for &id in ids {
        if !in_pages(prj, id) {
            return Err(tr_fmt!("No page or page item with id {}", id));
        }
    }
    // A region gives structure and values to what lies in it: it stays in effect, so it is left
    // out (it follows its page); a selection around devices often holds one.
    let regions = regions_among(prj, ids);
    let ids: Vec<u64> = ids.iter().copied().filter(|id| !regions.contains(id)).collect();
    if ids.is_empty() && !regions.is_empty() {
        return Err(tr("A region cannot belong to a model option").into());
    }
    let ids: BTreeSet<u64> = ids.into_iter().collect();
    for o in prj.model_options.options.iter_mut().filter(|o| o.name != name) {
        o.retain(|id| !ids.contains(&id));
    }
    option_mut(prj, name)?.members.extend(ids.iter().copied());
    if !active && prj.pages.iter().all(|p| ids.contains(&p.id)) {
        option_mut(prj, name)?.retain(|id| !ids.contains(&id));
        return Err(tr("An option cannot hide all pages").into());
    }
    settle(prj);
    Ok(ids.len())
}

/// The ids among `ids` that are regions: [`assign`] leaves them out.
pub fn regions_among(prj: &Project, ids: &[u64]) -> BTreeSet<u64> {
    let all: BTreeSet<u64> = prj.pages.iter().flat_map(|pg| pg.regions.iter().map(|r| r.id)).collect();
    ids.iter().copied().filter(|id| all.contains(id)).collect()
}

/// The note for regions [`assign`] left out (none for none).
pub fn regions_left_out(n: usize) -> Option<String> {
    (n > 0).then(|| tr_fmt!("{} regions were left out: a region cannot belong to a model option", n))
}

/// Content no longer belongs to an option; switched-off content is in effect again.
pub fn unassign(prj: &mut Project, ids: &[u64]) -> usize {
    let ids: BTreeSet<u64> = ids.iter().copied().collect();
    let n = prj.model_options.options.iter_mut().map(|o| o.retain(|id| !ids.contains(&id))).sum();
    settle(prj);
    n
}

/// [`assign`] into the section `section` of the option (roadmap F12.6), made when the option has none of that name;
/// empty: into no section. Without a section what is in one already stays there.
pub fn assign_to_section(prj: &mut Project, name: &str, section: &str, ids: &[u64]) -> Result<usize, String> {
    let n = assign(prj, name, ids)?;
    option_mut(prj, name)?.put_in_section(&ids.iter().copied().collect(), section.trim());
    Ok(n)
}

/// Renames the section `section` of the option `name`, into another one of that name too; without `new` it is
/// dissolved. Its objects stay in the option.
pub fn set_section(prj: &mut Project, name: &str, section: &str, new: Option<&str>) -> Result<(), String> {
    let o = option_mut(prj, name)?;
    let section = section.trim();
    let ids = o.sections.get(section).cloned().ok_or_else(|| tr_fmt!("Option {} has no section {}", name, section))?;
    let new = new.map(str::trim);
    if new == Some("") {
        return Err(tr("The section needs a name").into());
    }
    o.put_in_section(&ids, new.unwrap_or_default());
    Ok(())
}

/// Activates (puts back) or deactivates (takes out) the content of an option.
/// Returns the number of objects moved.
pub fn set_active(prj: &mut Project, name: &str, active: bool) -> Result<usize, String> {
    let o = prj.model_options.get(name).ok_or_else(|| tr_fmt!("No option {}", name))?;
    if o.active == active {
        return Ok(0);
    }
    if !active && prj.pages.iter().all(|p| o.members.contains(&p.id)) {
        return Err(tr("An option cannot hide all pages").into());
    }
    option_mut(prj, name)?.active = active;
    Ok(settle(prj))
}

/// Puts lost content ([`Project::lost_content`]) on the page `page` (id), a lost page after it: the objects
/// `ids`, or all without any. The number of a wire comes with it. What belongs to an inactive option stays
/// switched off there. Returns how many objects came back.
pub fn restore_lost(prj: &mut Project, page: u64, ids: &[u64]) -> Result<usize, String> {
    let at = prj.pages.iter().position(|pg| pg.id == page).ok_or_else(|| tr_fmt!("No page with id {}", page))?;
    let target = &prj.pages[at];
    let wanted: BTreeSet<u64> = ids.iter().copied().collect();
    if let Some(id) = wanted.iter().find(|id| !prj.model_options.lost.iter().any(|p| p.item.id() == **id)) {
        return Err(tr_fmt!("No option content is kept without a page under the id {}", id));
    }
    let chosen = |p: &Parked| wanted.is_empty() || p.item.is_in(&wanted);
    if prj.model_options.lost.iter().any(|p| chosen(p) && !matches!(p.item, Item::Page(_))) {
        if target.locked {
            return Err(tr_fmt!("Page {} is released: it cannot be changed", target.name));
        }
        if !prj.drawn_by_hand(target) {
            return Err(prj.built_in_cover_hint(target).unwrap_or_else(|| tr_fmt!("Page {} is no schematic, overview or graphics page: it takes no objects", target.name)));
        }
    }
    let (back, stay): (Vec<Parked>, Vec<Parked>) = std::mem::take(&mut prj.model_options.lost).into_iter().partition(chosen);
    prj.model_options.lost = stay;
    // As a switch counts them: the number of a wire and the box of a macro come along.
    let n = back.iter().filter(|p| p.item.numbered_line().is_none() && !matches!(p.item, Item::MacroBox(_))).count();
    let mut next = at + 1;
    for p in back {
        match p.item {
            Item::Page(pg) => {
                // It is another state of a page that is there: a free name, also among other structures.
                let taken: HashSet<&str> = prj.whole_pages().map(|x| x.name.as_str()).collect();
                let free = match taken.contains(pg.name.as_str()) {
                    true => (2..).map(|k| format!("{}.{k}", pg.name)).find(|n| !taken.contains(n.as_str())),
                    false => None,
                };
                prj.pages.insert(next, *pg);
                if let Some(name) = free {
                    prj.give_page_number(next, name);
                }
                next += 1;
            }
            item => prj.pages[at].switched_off.push(SwitchedOff { index: p.index, item }),
        }
    }
    settle(prj);
    Ok(n)
}

/// The project after the option `name` is switched and switched back, with the number of objects moved: the places of
/// the switched-off objects as a switch gives them. It differs from `prj` when these were edited around since (a page
/// added, an object before one deleted), and a [`crate::engine::TypedOp::SwitchOption`] is exact from it on.
pub fn there_and_back(prj: &Project, name: &str) -> Result<(usize, Project), String> {
    let mut out = prj.clone();
    let was = prj.model_options.get(name).is_some_and(|o| o.active);
    let n = set_active(&mut out, name, !was)?;
    set_active(&mut out, name, was)?;
    Ok((n, out))
}

/// The options whose condition on the configurator options says otherwise than they are, with the state it gives; an
/// option whose condition holds also switches the others of its group off, those switched by hand too. Those to switch on
/// come first, so that a page stays. Refused when the conditions of several options of a group hold.
pub fn by_conditions(prj: &Project) -> Result<Vec<(String, bool)>, String> {
    let wanted: Vec<(String, bool)> = prj
        .model_options
        .options
        .iter()
        .filter(|o| !o.condition.trim().is_empty())
        .map(|o| Ok((o.name.clone(), prj.configuration.holds(&o.condition)?)))
        .collect::<Result<_, String>>()?;
    let mut wanted: BTreeMap<String, bool> = wanted.into_iter().collect();
    let options = &prj.model_options.options;
    let mut chosen: BTreeMap<&str, &str> = BTreeMap::new();
    for o in options.iter().filter(|o| !o.group.is_empty() && wanted.get(&o.name) == Some(&true)) {
        if let Some(other) = chosen.insert(&o.group, &o.name) {
            return Err(tr_fmt!("The conditions of the options {} and {} both hold, but only one option of the group {} can be active", other, o.name, o.group));
        }
    }
    for o in options {
        if chosen.get(o.group.as_str()).is_some_and(|name| *name != o.name) {
            wanted.insert(o.name.clone(), false);
        }
    }
    let mut out: Vec<(String, bool)> = options.iter().filter_map(|o| wanted.get(&o.name).filter(|w| **w != o.active).map(|w| (o.name.clone(), *w))).collect();
    out.sort_by_key(|(_, active)| !active);
    Ok(out)
}

/// The id is a page or an item on a page.
pub fn in_pages(prj: &Project, id: u64) -> bool {
    prj.pages.iter().any(|p| p.id == id || item_ids(p).contains(&id))
}

/// The order of all pages: those of the project and the switched-off ones (also `extra`),
/// each where its order says when it was taken out.
fn page_order<'a>(prj: &'a Project, extra: impl IntoIterator<Item = &'a Parked>) -> Vec<u64> {
    let mut order: Vec<u64> = prj.pages.iter().map(|p| p.id).collect();
    for p in prj.model_options.switched_off_pages.iter().chain(extra) {
        let id = p.item.id();
        let Some(me) = p.order.iter().position(|x| *x == id) else { continue };
        if order.contains(&id) {
            continue;
        }
        // After the nearest page that came before it, past the others that did.
        let earlier = &p.order[..me];
        let mut at = earlier.iter().rev().find_map(|x| order.iter().position(|y| y == x)).map_or(0, |i| i + 1);
        while at < order.len() && earlier.contains(&order[at]) {
            at += 1;
        }
        order.insert(at, id);
    }
    order
}

/// Where a switched-off page goes back: after the nearest page of the project that comes
/// before it (`pending`: pages still to be put back).
fn page_at(prj: &Project, p: &Parked, pending: &[Parked]) -> usize {
    let id = p.item.id();
    let order = page_order(prj, std::iter::once(p).chain(pending));
    if let Some(me) = order.iter().position(|x| *x == id).filter(|_| !p.order.is_empty()) {
        return order[..me].iter().rev().find_map(|x| prj.pages.iter().position(|pg| pg.id == *x)).map_or(0, |i| i + 1);
    }
    // Files of older versions: after the page that was before it.
    if p.page == 0 {
        0
    } else {
        prj.pages.iter().position(|x| x.id == p.page).map(|i| i + 1).unwrap_or(p.index.min(prj.pages.len()))
    }
}

/// An object that can be in a list of a page: what [`settle_list`] moves.
trait Part: Sized {
    fn wrap(self) -> Item;
    fn unwrap(item: Item) -> Option<Self>;
    fn is(item: &Item) -> bool;
}

macro_rules! parts {
    ($($variant:ident: $t:ty, $wrap:expr, $unwrap:expr);* $(;)?) => {$(
        impl Part for $t {
            fn wrap(self) -> Item {
                Item::$variant($wrap(self))
            }
            fn unwrap(item: Item) -> Option<Self> {
                match item {
                    Item::$variant(x) => Some($unwrap(x)),
                    _ => None,
                }
            }
            fn is(item: &Item) -> bool {
                matches!(item, Item::$variant(_))
            }
        }
    )*};
}

parts! {
    Symbol: SymbolInst, Box::new, |x: Box<SymbolInst>| *x;
    Wire: Wire, Box::new, |x: Box<Wire>| *x;
    Text: TextItem, std::convert::identity, std::convert::identity;
    Shape: Shape, std::convert::identity, std::convert::identity;
    Dimension: Dimension, std::convert::identity, std::convert::identity;
    Image: ImageItem, std::convert::identity, std::convert::identity;
    ConnDef: ConnDef, std::convert::identity, std::convert::identity;
    CableDef: CableDef, std::convert::identity, std::convert::identity;
    Junction: Junction, std::convert::identity, std::convert::identity;
    StructureBox: structure::StructureBox, std::convert::identity, std::convert::identity;
    MacroBox: macro_box::MacroBox, std::convert::identity, std::convert::identity;
    RefDrawing: RefDrawing, Box::new, |x: Box<RefDrawing>| *x;
}

/// Moves the objects of one kind between `list` and `held`: those of `off` are in `held`, the
/// others in `list`, each at its place among all of them. Nothing changes when they are there
/// already. Returns how many moved, without the points placed for numbers.
fn settle_list<T: Part>(list: &mut Vec<T>, id: impl Fn(&T) -> (u64, Option<u64>), held: &mut Vec<SwitchedOff>, off: &BTreeSet<u64>) -> usize {
    let is_off = |x: &T| {
        let (id, line) = id(x);
        off.contains(&id) || line.is_some_and(|line| off.contains(&line))
    };
    if !list.iter().any(is_off) && !held.iter().any(|h| T::is(&h.item) && !h.item.is_in(off)) {
        return 0;
    }
    let (own, others): (Vec<_>, Vec<_>) = std::mem::take(held).into_iter().partition(|h| T::is(&h.item));
    *held = others;
    let mut mine: Vec<(usize, T)> = own.into_iter().filter_map(|h| Some((h.index, T::unwrap(h.item)?))).collect();
    mine.sort_by_key(|(index, _)| *index);
    let was_off: HashSet<u64> = mine.iter().map(|(_, x)| id(x).0).collect();
    for (index, x) in mine {
        list.insert(index.min(list.len()), x);
    }
    let mut moved = 0;
    for (index, x) in std::mem::take(list).into_iter().enumerate() {
        let (now, (id, line)) = (is_off(&x), id(&x));
        moved += usize::from(now != was_off.contains(&id) && line.is_none());
        if now {
            held.push(SwitchedOff { index, item: x.wrap() });
        } else {
            list.push(x);
        }
    }
    moved
}

/// What of a page in effect keeps the box of a placed macro there: not the regions, which stay in effect when
/// all else the macro placed is switched off, and not what is no item on the sheet.
fn keeps_macro_box(pg: &Page) -> HashSet<u64> {
    let mut ids: HashSet<u64> = item_ids(pg).into_iter().collect();
    pg.regions.iter().for_each(|r| _ = ids.remove(&r.id));
    pg.conn_defs.iter().filter(|c| c.hidden || c.planned().is_some()).for_each(|c| _ = ids.remove(&c.id));
    ids
}

/// The boxes of placed macros of which nothing is in effect on `pg` and something is among `held`: they are
/// switched off with it.
fn empty_macro_boxes(pg: &Page, held: &[SwitchedOff]) -> BTreeSet<u64> {
    let boxes: Vec<&macro_box::MacroBox> = pg.macro_boxes.iter().chain(held.iter().filter_map(|h| if let Item::MacroBox(b) = &h.item { Some(b) } else { None })).collect();
    if boxes.is_empty() {
        return BTreeSet::new();
    }
    let (on, off) = (keeps_macro_box(pg), held.iter().map(|h| h.item.id()).collect::<HashSet<u64>>());
    boxes.into_iter().filter(|b| b.items.iter().any(|id| off.contains(id)) && !b.items.iter().any(|id| on.contains(id))).map(|b| b.id).collect()
}

/// The boxes of placed macros in effect on `pg` only because of `members`: those that came back with them.
pub(crate) fn macro_boxes_of(pg: &Page, members: &BTreeSet<u64>) -> Vec<u64> {
    if !pg.macro_boxes.iter().any(|b| b.items.iter().any(|id| members.contains(id))) {
        return Vec::new();
    }
    let on = keeps_macro_box(pg);
    let only = |b: &&macro_box::MacroBox| {
        let mut live = b.items.iter().filter(|id| on.contains(id)).peekable();
        live.peek().is_some() && live.all(|id| members.contains(id))
    };
    pg.macro_boxes.iter().filter(only).map(|b| b.id).collect()
}

fn settle_page(pg: &mut Page, off: &BTreeSet<u64>) -> usize {
    let mut held = std::mem::take(&mut pg.switched_off);
    let mut n = settle_list(&mut pg.symbols, |x| (x.id, None), &mut held, off);
    n += settle_list(&mut pg.wires, |x| (x.id, None), &mut held, off);
    n += settle_list(&mut pg.texts, |x| (x.id, None), &mut held, off);
    // The drawn lists only of a page where one of them changes: a page on disk is not loaded for nothing.
    let drawn = |h: &SwitchedOff| matches!(h.item, Item::Shape(_) | Item::Dimension(_) | Item::Image(_) | Item::RefDrawing(_));
    if pg.drawn_ids().iter().any(|id| off.contains(id)) || held.iter().any(|h| drawn(h) && !h.item.is_in(off)) {
        n += settle_list(pg.graphics_mut().shapes_mut(), |x| (x.id, None), &mut held, off);
        n += settle_list(pg.graphics_mut().dimensions_mut(), |x| (x.id, None), &mut held, off);
        n += settle_list(pg.graphics_mut().images_mut(), |x| (x.id, None), &mut held, off);
        n += settle_list(pg.graphics_mut().ref_drawings_mut(), |x| (x.id, None), &mut held, off);
    }
    n += settle_list(&mut pg.conn_defs, |x| (x.id, x.hidden.then_some(x.line)), &mut held, off);
    n += settle_list(&mut pg.cable_defs, |x| (x.id, None), &mut held, off);
    n += settle_list(&mut pg.junctions, |x| (x.id, None), &mut held, off);
    n += settle_list(&mut pg.structure_boxes, |x| (x.id, None), &mut held, off);
    // Not counted, as the points placed for numbers.
    if !held.is_empty() {
        let empty = empty_macro_boxes(pg, &held);
        settle_list(&mut pg.macro_boxes, |x| (x.id, None), &mut held, &empty);
    }
    // One order whatever was switched first: by kind, then by place.
    let kind = |item: &Item| match item {
        Item::Page(_) => 0,
        Item::Symbol(_) => 1,
        Item::Wire(_) => 2,
        Item::Text(_) => 3,
        Item::Shape(_) => 4,
        Item::Dimension(_) => 5,
        Item::Image(_) => 6,
        Item::ConnDef(_) => 7,
        Item::CableDef(_) => 8,
        Item::Junction(_) => 9,
        Item::StructureBox(_) => 10,
        Item::MacroBox(_) => 11,
        Item::RefDrawing(_) => 12,
    };
    held.sort_by_key(|h| (kind(&h.item), h.index));
    pg.switched_off = held;
    n
}

/// The one filter of the model options: what belongs to an inactive option is switched off, everything
/// else is in effect, each at its place. Runs when a project is opened, an option is switched or gets
/// other content, and projects are joined; a second run changes nothing. Content whose page is
/// gone and a different copy of an object that is there already are kept apart
/// ([`Project::lost_content`]). Returns how many objects moved, a page with what is on it as one.
pub fn settle(prj: &mut Project) -> usize {
    prj.model_options.parked.0 = false;
    let off = prj.model_options.switched_off_members();
    if off.is_empty() && !prj.holds_switched_off() {
        return 0;
    }
    place_lost(prj);
    set_copies_apart(prj);
    let mut moved: HashSet<u64> = HashSet::new();
    let (stay, mut back): (Vec<Parked>, Vec<Parked>) = std::mem::take(&mut prj.model_options.switched_off_pages).into_iter().partition(|p| off.contains(&p.item.id()));
    prj.model_options.switched_off_pages = stay;
    while !back.is_empty() {
        let p = back.remove(0);
        let at = page_at(prj, &p, &back);
        if let Item::Page(pg) = p.item {
            moved.insert(pg.id);
            prj.pages.insert(at, *pg);
        }
    }
    // A project has a page: when joined projects would leave none, all stay.
    let leave = prj.pages.iter().any(|pg| off.contains(&pg.id)) && !prj.pages.iter().all(|pg| off.contains(&pg.id));
    if leave || !moved.is_empty() {
        let order = page_order(prj, []);
        let gone: Vec<Page> = prj.pages.iter().filter(|pg| leave && off.contains(&pg.id)).cloned().collect();
        prj.pages.retain(|pg| !leave || !off.contains(&pg.id));
        moved.extend(gone.iter().map(|pg| pg.id));
        prj.model_options.switched_off_pages.extend(gone.into_iter().map(|pg| Parked { page: 0, index: 0, item: Item::Page(Box::new(pg)), order: Vec::new() }));
        // Every switched-off page by its place among all pages, whatever was switched before: switching back gives the
        // same project ([`crate::engine::TypedOp::SwitchOption`]).
        let place: HashMap<u64, usize> = order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let on: HashSet<u64> = prj.pages.iter().map(|pg| pg.id).collect();
        for p in &mut prj.model_options.switched_off_pages {
            if let Some(&i) = place.get(&p.item.id()) {
                (p.page, p.index) = (order[..i].iter().rev().copied().find(|id| on.contains(id)).unwrap_or(0), i);
                p.order.clone_from(&order);
            }
        }
        prj.model_options.switched_off_pages.sort_by_key(|p| place.get(&p.item.id()).copied());
    }
    let mut n = moved.len();
    let mut place = |pg: &mut Page| {
        let items = settle_page(pg, &off);
        n += if moved.contains(&pg.id) { 0 } else { items };
    };
    prj.pages.update(&mut place);
    prj.model_options.switched_off_pages_mut().for_each(place);
    n
}

/// The content part of a change of the options that a version parking content in them wrote (a line of its
/// journal): what the change parked is switched off here, what it put back is on a page again. Content
/// the change leaves as it was, this project keeps as it has it. Follow with [`settle`].
pub(crate) fn follow_parked(prj: &mut Project, before: &ModelOptions, after: &ModelOptions) {
    let held = |o: &ModelOptions| o.switched_off_pages.iter().chain(&o.lost).cloned().collect::<Vec<Parked>>();
    let (old, new) = (held(before), held(after));
    let come: Vec<Parked> = new.iter().filter(|p| !old.contains(p)).cloned().collect();
    let still: HashSet<u64> = new.iter().map(|p| p.item.id()).collect();
    let mut gone: HashSet<u64> = old.iter().map(|p| p.item.id()).filter(|id| !still.contains(id) && in_pages(prj, *id)).collect();
    gone.extend(come.iter().map(|p| p.item.id()));
    let keep = |p: &Parked| !gone.contains(&p.item.id());
    prj.model_options.switched_off_pages.retain(keep);
    prj.model_options.lost.retain(keep);
    prj.whole_pages_mut_if(|pg| !pg.switched_off.is_empty()).for_each(|pg| pg.switched_off.retain(|s| !gone.contains(&s.item.id())));
    for p in come {
        let list = if matches!(p.item, Item::Page(_)) { &mut prj.model_options.switched_off_pages } else { &mut prj.model_options.lost };
        list.push(p);
    }
}

/// Gives the lost items whose page is there (again) to their page.
fn place_lost(prj: &mut Project) {
    for p in std::mem::take(&mut prj.model_options.lost) {
        let on = p.page;
        let home = (on != 0 && !matches!(p.item, Item::Page(_))).then(|| prj.whole_pages_mut_if(move |pg| pg.id == on).next()).flatten();
        match home {
            Some(pg) => pg.switched_off.push(SwitchedOff { index: p.index, item: p.item }),
            None => prj.model_options.lost.push(p),
        }
    }
}

/// Takes the switched-off copies of objects that are there already out: an equal one goes, a different
/// one is kept as lost content with an id of its own.
fn set_copies_apart(prj: &mut Project) {
    let mut seen: HashSet<u64> = prj.pages.iter().flat_map(|pg| std::iter::once(pg.id).chain(item_ids(pg))).collect();
    let mut copies: Vec<Item> = Vec::new();
    for p in std::mem::take(&mut prj.model_options.switched_off_pages) {
        if seen.contains(&p.item.id()) {
            copies.push(p.item);
            continue;
        }
        if let Item::Page(pg) = &p.item {
            seen.insert(pg.id);
            seen.extend(item_ids(pg));
        }
        prj.model_options.switched_off_pages.push(p);
    }
    for pg in prj.whole_pages_mut_if(|pg| !pg.switched_off.is_empty()) {
        let boxes: HashSet<u64> = pg.macro_boxes.iter().map(|b| b.id).collect();
        pg.switched_off.retain(|s| {
            // The box of a macro belongs to its page: a page copied without new ids for it may repeat its id.
            if matches!(s.item, Item::MacroBox(_)) {
                return !boxes.contains(&s.item.id());
            }
            let first = seen.insert(s.item.id());
            if !first {
                copies.push(s.item.clone());
            }
            first
        });
    }
    for mut item in copies {
        if held_as(prj, item.id()).is_some_and(|held| held == item) {
            continue;
        }
        let before = whole_ids(&item);
        renew(prj, &mut item);
        // It belongs to the options of the object it is a copy of.
        let renewed: HashMap<u64, u64> = before.into_iter().zip(whole_ids(&item)).collect();
        for o in &mut prj.model_options.options {
            let from = o.clone();
            o.take_members(&from, |id| renewed.get(&id).copied());
        }
        prj.model_options.lost.push(Parked { page: 0, index: 0, item, order: Vec::new() });
    }
}

/// The object `id` as a page holds it, in effect or not.
fn held_as(prj: &Project, id: u64) -> Option<Item> {
    fn of<T: Part + Clone>(list: &[T], found: impl Fn(&T) -> bool) -> Option<Item> {
        list.iter().find(|x| found(x)).cloned().map(Part::wrap)
    }
    if let Some(pg) = prj.whole_pages().find(|pg| pg.id == id) {
        return Some(Item::Page(Box::new(pg.clone())));
    }
    prj.whole_pages().find_map(|pg| {
        let drawn = || {
            let g = pg.drawn_ids().contains(&id).then(|| pg.graphics())?;
            of(g.shapes(), |x| x.id == id).or_else(|| of(g.dimensions(), |x| x.id == id)).or_else(|| of(g.images(), |x| x.id == id)).or_else(|| of(g.ref_drawings(), |x| x.id == id))
        };
        of(&pg.symbols, |x| x.id == id)
            .or_else(|| of(&pg.wires, |x| x.id == id))
            .or_else(|| of(&pg.texts, |x| x.id == id))
            .or_else(drawn)
            .or_else(|| of(&pg.conn_defs, |x| x.id == id))
            .or_else(|| of(&pg.cable_defs, |x| x.id == id))
            .or_else(|| of(&pg.junctions, |x| x.id == id))
            .or_else(|| of(&pg.structure_boxes, |x| x.id == id))
            .or_else(|| pg.switched_off.iter().find(|s| s.item.id() == id).map(|s| s.item.clone()))
    })
}

/// The id of `item` and those of all that is on it, in the order of the lists of a page with all of it in effect.
fn whole_ids(item: &Item) -> Vec<u64> {
    let mut ids = vec![item.id()];
    if let Item::Page(pg) = item {
        let mut pg = pg.clone();
        pg.switch_all_on();
        ids.extend(item_ids(&pg));
    }
    ids
}

/// Gives `item` and what is on it new ids.
fn renew(prj: &mut Project, item: &mut Item) {
    match item {
        Item::Page(pg) => {
            pg.drop_provenance();
            pg.id = prj.new_id();
            // In effect while they get them, so that a point keeps its wire whichever of them is off.
            let off: Vec<u64> = pg.switched_off.iter().map(|s| s.item.id()).collect();
            pg.switch_all_on();
            let mut off_now = BTreeSet::new();
            let mut new = HashMap::new();
            item_ids_mut(pg, |id| {
                let old = std::mem::replace(id, prj.new_id());
                new.insert(old, *id);
                if off.contains(&old) {
                    off_now.insert(*id);
                }
            });
            let new = |id: u64| new.get(&id).copied().unwrap_or(id);
            pg.moved_lines.iter_mut().for_each(|l| (l.wire, l.symbol) = (new(l.wire), new(l.symbol)));
            settle_page(pg, &off_now);
        }
        Item::Symbol(x) => x.id = prj.new_id(),
        Item::Wire(x) => x.id = prj.new_id(),
        Item::Text(x) => x.id = prj.new_id(),
        Item::Shape(x) => x.id = prj.new_id(),
        Item::Dimension(x) => x.id = prj.new_id(),
        Item::Image(x) => x.id = prj.new_id(),
        Item::ConnDef(x) => x.id = prj.new_id(),
        Item::CableDef(x) => x.id = prj.new_id(),
        Item::Junction(x) => x.id = prj.new_id(),
        Item::StructureBox(x) => x.id = prj.new_id(),
        Item::MacroBox(x) => x.id = prj.new_id(),
        Item::RefDrawing(x) => x.id = prj.new_id(),
    }
}

/// [`page_count`] of every option, the pages gone through once.
pub fn page_counts(prj: &Project) -> Vec<usize> {
    let pages: std::collections::HashSet<u64> = prj.whole_pages().map(|pg| pg.id).collect();
    prj.model_options.options.iter().map(|o| o.members.iter().filter(|id| pages.contains(id)).count()).collect()
}

/// Number of members of an option that are pages.
pub fn page_count(prj: &Project, o: &ModelOption) -> usize {
    prj.whole_pages().filter(|pg| o.members.contains(&pg.id)).count()
}
