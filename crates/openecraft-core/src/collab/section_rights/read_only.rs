//! What of a project may not be edited, so that an editor shows it before an edit is refused: the answers of the judge that
//! refuses the edits, asked of one state of the project ([`held::read_only`], [`SectionRights::read_only`]).

use super::*;
use crate::engine::PROJECT;
use crate::macro_boxes;
use crate::macro_class::instances;
use crate::macros::MacroLibrary;

mod cells;
mod lists;

/// What may not be edited, with the reasons the refusals give. An object it does not know (a new one) may be edited as far
/// as it tells.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadOnly {
    /// Every edit is refused: the filter of a section fails.
    all: Option<String>,
    /// The pages on which nothing may be drawn.
    pages: BTreeMap<u64, String>,
    /// The pages that may not be deleted.
    kept: BTreeSet<u64>,
    /// The symbols whose texts may not change.
    texts: BTreeSet<u64>,
    /// The symbols whose properties kept in rows may not change.
    rows: BTreeSet<u64>,
    /// The pages outside the section whose data may change: a device first drawn there is outside too.
    beyond: BTreeSet<u64>,
    /// The devices and cables whose data may not change, by tag.
    devices: BTreeMap<String, String>,
    cables: BTreeMap<String, String>,
    /// The devices and cables that may not be renamed.
    names: BTreeMap<String, String>,
    cable_names: BTreeMap<String, String>,
    /// The cables that may not be deleted, and those that may not get another part though their data may change.
    cable_rows: BTreeMap<String, String>,
    cable_parts: BTreeMap<String, String>,
    /// The devices and cables of which nothing may be placed or drawn, on whatever page.
    symbols: BTreeMap<String, String>,
    lines: BTreeMap<String, String>,
    /// The data of the whole project that may not change, by field ([`WHOLE`]).
    whole: BTreeMap<&'static str, String>,
}

/// The fields of the project [`ReadOnly::whole`] tells about beside the inspection: they belong to no section.
const WHOLE: [&str; 7] = ["component_classes", "harnesses", "layout", "parts", "plc", "potentials", "symbols"];

impl ReadOnly {
    /// Adds what `judge`, made of one state of the project as before and after, refuses.
    // shortcut: walks the whole project once per step while a section limits it, as `held::refused` does; follow the pages
    // the step names when that is felt on large projects.
    pub(super) fn add(&mut self, judge: Result<Judge, String>) {
        let judge = match judge {
            Ok(judge) => judge,
            Err(e) => {
                self.all.get_or_insert(e);
                return;
            }
        };
        let drawn: HashSet<&str> = judge.was.symbols.values().filter(|s| !s.is_cable_symbol()).map(|s| s.tag.as_str()).collect();
        // The items of the panel layout follow a rename that both rights allow ([`Judge::renamed`]); any other changes the layout.
        let placed: HashSet<&str> = judge.was.prj.layout.enclosures.iter().flat_map(|e| &e.items).flat_map(|i| [i.tag.as_str(), i.owner_device.as_str()]).collect();
        let layout = |tag: &str| {
            let held = [&judge.pages, &judge.data].into_iter().flatten().all(|l| l.has(0, |h| h.devices.contains(tag)));
            if held || !placed.contains(tag) { Ok(()) } else { judge.project("layout") }
        };
        for tag in &judge.was.devices {
            if let Err(e) = judge.renames(tag, drawn.contains(tag)).and_then(|()| layout(tag)) {
                self.names.entry(tag.to_string()).or_insert(e);
            }
            if let Err(e) = judge.device(&judge.pages, tag) {
                self.symbols.entry(tag.to_string()).or_insert(e);
            }
            if let Err(e) = judge.device(&judge.data, tag) {
                self.devices.entry(tag.to_string()).or_insert(e);
            }
        }
        let lines = first_pages(judge.was.prj);
        let (named, bound) = (judge.named_cables(), judge.bound_cables());
        let symbols: HashSet<&str> = judge.was.symbols.values().filter(|s| s.is_cable_symbol()).map(|s| s.tag.as_str()).collect();
        for tag in &judge.was.cables {
            let name = judge.renames_cable(tag, lines.contains_key(tag) || symbols.contains(tag)).and_then(|()| named.get(tag).map_or(Ok(()), |e| Err(e.clone())));
            if let Some(e) = name.as_ref().err().or_else(|| bound.get(tag)) {
                self.cable_rows.entry(tag.to_string()).or_insert_with(|| e.clone());
            }
            if let Err(e) = name {
                // A cable symbol that is renamed as a device renames its cable (`ops::rename_device`).
                if symbols.contains(tag) && !drawn.contains(tag) {
                    self.names.entry(tag.to_string()).or_insert_with(|| e.clone());
                }
                self.cable_names.entry(tag.to_string()).or_insert(e);
            }
            if let Err(e) = judge.cable(&judge.pages, tag) {
                self.lines.entry(tag.to_string()).or_insert(e);
            }
            if let Err(e) = judge.cable(&judge.data, tag) {
                self.cables.entry(tag.to_string()).or_insert(e);
            }
        }
        for field in WHOLE {
            if let Err(e) = judge.project(field) {
                self.whole.entry(field).or_insert(e);
            }
        }
        let results = || FieldValue::inspection(Default::default());
        if let Err(e) = judge.field(&results(), &results()) {
            self.whole.entry("inspection").or_insert(e);
        }
        // The answers for the texts and the rows of a symbol are those of every symbol of its device on pages alike.
        let mut known: HashMap<(bool, Option<Owner>), (bool, bool)> = HashMap::new();
        for p in &judge.was.prj.pages {
            let shut = judge.page(&judge.pages, p.id).err();
            for s in &p.symbols {
                let texts = || {
                    let other = SymbolInst { label: format!("{} ", s.label), ..s.clone() };
                    judge.item(p.id, Some(&Object::Symbol(Box::new(s.clone()))), Some(&Object::Symbol(Box::new(other)))).is_err()
                };
                let (texts, rows) = *known.entry((shut.is_some(), owner_of_symbol(s))).or_insert_with(|| (texts(), judge.row(&RowOf::Item(p.id, owner_of_symbol(s))).is_err()));
                if rows {
                    self.rows.insert(s.id);
                }
                if texts {
                    self.texts.insert(s.id);
                    // A symbol that names the part of its cable gets the new one with it; a further placement names none.
                    let f = Some(judge.was.prj.function_of(s)).filter(|f| f.id == s.id);
                    let number = f.and_then(|f| f.values.get("function.part_number").filter(|n| !n.is_empty()).zip(judge.was.prj.cable(f.values.cable())));
                    if let Some((_, c)) = number.filter(|(n, c)| c.part == **n) {
                        let why = shut.clone().or_else(|| judge.owner(&judge.pages, &owner_of_symbol(s)?).err());
                        self.cable_parts.entry(c.tag.clone()).or_insert(why.unwrap_or_default());
                    }
                }
            }
            if judge.page(&judge.data, p.id).is_err() {
                self.beyond.insert(p.id);
            }
            if judge.whole_page(p).is_err() {
                self.kept.insert(p.id);
            }
            if let Some(e) = shut {
                self.pages.entry(p.id).or_insert(e);
            }
        }
    }

    /// Why nothing may be drawn, moved or deleted on the page `id`.
    pub fn page(&self, id: u64) -> Option<&str> {
        self.all.as_ref().or_else(|| self.pages.get(&id)).map(String::as_str)
    }

    /// Whether the page `id` may not be deleted for what is on it. A delete that takes a device out of the section, as its
    /// main function goes, is refused only when it is made.
    pub fn keeps(&self, id: u64) -> bool {
        self.all.is_some() || self.kept.contains(&id)
    }

    /// Why the texts of the symbol `s` on the page `page` may not change.
    pub fn texts(&self, page: u64, s: &SymbolInst) -> Option<&str> {
        if self.all.is_none() && !self.texts.contains(&s.id) {
            return None;
        }
        self.page(page).or_else(|| self.data_of(s))
    }

    /// Why the properties of the symbol `s` on the page `page` may not change that are kept in rows beside it.
    fn symbol_rows(&self, page: u64, s: &SymbolInst) -> Option<&str> {
        if self.all.is_none() && !self.rows.contains(&s.id) {
            return None;
        }
        self.page(page).or_else(|| self.data_of(s))
    }

    /// Why the data of the device `tag` may not change.
    pub fn device(&self, tag: &str) -> Option<&str> {
        self.all.as_ref().or_else(|| self.devices.get(tag)).map(String::as_str)
    }

    /// Why the device `tag` may not be renamed: its symbols and its data decide, each by its own right. A rename that
    /// also changes other data naming the device than its items in the panel layout is refused only when it is made.
    pub fn name(&self, tag: &str) -> Option<&str> {
        self.all.as_ref().or_else(|| self.names.get(tag)).map(String::as_str)
    }

    /// Why no function of the device `tag` may be placed, on whatever page.
    pub fn symbols(&self, tag: &str) -> Option<&str> {
        self.all.as_ref().or_else(|| self.symbols.get(tag)).map(String::as_str)
    }

    /// Why the data of the cable `tag` may not change.
    pub fn cable(&self, tag: &str) -> Option<&str> {
        self.all.as_ref().or_else(|| self.cables.get(tag)).map(String::as_str)
    }

    /// Why the cable `tag` may not be renamed, as [`ReadOnly::name`] for a device.
    pub fn cable_name(&self, tag: &str) -> Option<&str> {
        self.all.as_ref().or_else(|| self.cable_names.get(tag)).map(String::as_str)
    }

    /// Why the cable `tag` may not be deleted: its data goes, and what is drawn of it is taken off it. A deletion that also
    /// changes a device made of its material or an option switched off is refused only when it is made.
    pub fn cable_row(&self, tag: &str) -> Option<&str> {
        self.all.as_ref().or_else(|| self.cable_rows.get(tag)).map(String::as_str)
    }

    /// Why the cable `tag` may not get another part, which its symbols name too. A part that renames the cores of wires on a
    /// page that is read only is refused only when it is chosen.
    pub fn cable_part(&self, tag: &str) -> Option<&str> {
        self.cable(tag).or_else(|| self.cable_parts.get(tag).map(String::as_str))
    }

    /// Why no definition of the cable `tag` may be drawn, on whatever page.
    pub fn lines(&self, tag: &str) -> Option<&str> {
        self.all.as_ref().or_else(|| self.lines.get(tag)).map(String::as_str)
    }

    /// Why the parts of the project may not change, whatever devices use them.
    pub fn parts(&self) -> Option<&str> {
        self.whole("parts")
    }

    /// Why the panel layout may not change, whatever devices its items are of.
    pub fn layout(&self) -> Option<&str> {
        self.whole("layout")
    }

    /// Why the PLC hardware may not change: stations, racks, bus systems and their connections. The settings of a card
    /// are data of its device.
    pub fn plc(&self) -> Option<&str> {
        self.whole("plc")
    }

    /// Why the potentials, the wire defaults and the colour codes may not change.
    pub fn potentials(&self) -> Option<&str> {
        self.whole("potentials")
    }

    /// Why the symbols of the project may not change, nor get new ones.
    pub fn library(&self) -> Option<&str> {
        self.whole("symbols")
    }

    /// Why the macros the project keeps may not change.
    fn macros(&self) -> Option<&str> {
        self.whole("component_classes")
    }

    /// Why the inspection results may not change, whatever circuit they are of.
    pub fn inspection(&self) -> Option<&str> {
        self.whole("inspection")
    }

    fn whole(&self, field: &str) -> Option<&str> {
        self.all.as_ref().or_else(|| self.whole.get(field)).map(String::as_str)
    }

    /// Nothing is kept.
    pub fn is_empty(&self) -> bool {
        *self == ReadOnly::default()
    }

    /// Why the items `ids` of the page `page` may not be deleted and drawn anew: the page, their devices and cables, and the pages
    /// with further placements of their functions, which are linked to the new ones.
    fn redraws(&self, prj: &Project, page: &Page, ids: &BTreeSet<u64>) -> Option<&str> {
        let symbols = page.symbols.iter().filter(|s| ids.contains(&s.id)).filter(|s| !s.tag.is_empty());
        let lines = page.wires.iter().map(|w| (w.id, &w.cable)).chain(page.cable_defs.iter().map(|d| (d.id, &d.cable))).filter(|(id, cable)| ids.contains(id) && !cable.is_empty());
        self.page(page.id).or_else(|| symbols.map(|s| if s.is_cable_symbol() { self.lines(&s.tag) } else { self.symbols(&s.tag) }).chain(lines.map(|(_, c)| self.lines(c))).flatten().next())
            .or_else(|| prj.pages.iter().filter(|p| p.symbols.iter().any(|s| ids.contains(&s.function))).find_map(|p| self.page(p.id)))
    }

    /// Why the change from `was` to `now` is refused for what it reaches beside the pages: the rows of cables and devices, and
    /// the harnesses, parts, symbols and macros of the project.
    fn reached(&self, was: &Project, now: &Project) -> Option<&str> {
        fn changed<'a, T: PartialEq>(a: &'a ByDevice<T>, b: &'a ByDevice<T>) -> impl Iterator<Item = &'a String> {
            a.iter().filter(|(tag, row)| b.get(tag.as_str()) != Some(*row)).map(|(tag, _)| tag)
        }
        let after: HashMap<u64, &Cable> = now.cables.iter().map(|c| (c.id, c)).collect();
        let cable = was.cables.iter().filter(|c| after.get(&c.id).is_none_or(|d| !Cable::same_list(std::slice::from_ref(*d), std::slice::from_ref(*c)))).find_map(|c| self.cable(&c.tag));
        let rows = || changed(&was.strips, &now.strips).chain(changed(&was.plugs, &now.plugs)).chain(changed(&was.plc_cards, &now.plc_cards)).chain(changed(&was.devices, &now.devices));
        cable
            .or_else(|| rows().find_map(|tag| self.device(tag)))
            .or_else(|| self.whole("harnesses").filter(|_| was.harnesses != now.harnesses))
            .or_else(|| self.parts().filter(|_| was.parts != now.parts))
            .or_else(|| self.library().filter(|_| was.symbols != now.symbols))
            .or_else(|| self.macros().filter(|_| was.component_classes != now.component_classes))
    }

    /// Why the change in place from `was` to `now` is refused for the items it changes, adds or takes away, and the properties
    /// it sets: the page, the devices and cables whose symbols and lines come and go, and the texts of those that stay.
    fn rewrites(&self, was: &Project, now: &Project) -> Option<&str> {
        let lines = |p: &Page| -> BTreeMap<u64, String> {
            let wires = p.wires.iter().map(|w| (w.id, &w.cable)).chain(p.conn_defs.iter().map(|d| (d.id, &d.cable))).chain(p.cable_defs.iter().map(|d| (d.id, &d.cable)));
            wires.filter(|(_, cable)| !cable.is_empty()).map(|(id, cable)| (id, cable.clone())).collect()
        };
        let drawn = |s: &SymbolInst| if s.is_cable_symbol() { self.lines(&s.tag) } else { self.symbols(&s.tag) };
        let on_pages = was.pages.iter().zip(&now.pages).filter(|(a, b)| a != b).find_map(|(a, b)| {
            let (had, has): ([HashMap<u64, &SymbolInst>; 2], _) = ([a, b].map(|p| p.symbols.iter().map(|s| (s.id, s)).collect()), [a, b].map(lines));
            let symbol = |id: &u64| match (had[0].get(id), had[1].get(id)) {
                (Some(x), Some(y)) if (&x.tag, x.function) == (&y.tag, y.function) => self.texts(a.id, x).filter(|_| with_texts_of(x, y) != **x),
                (x, y) => x.or(y).filter(|s| !s.tag.is_empty()).and_then(|s| drawn(s)),
            };
            let line = |id: &u64| (has[0].get(id) != has[1].get(id)).then(|| has.iter().find_map(|l| self.lines(l.get(id)?)))?;
            self.page(a.id).or_else(|| had.iter().flat_map(HashMap::keys).find_map(symbol)).or_else(|| has.iter().flat_map(BTreeMap::keys).find_map(line))
        });
        // The rows of properties, each of the object it is about; those of new objects are nobody's yet.
        let (a, b) = (was.property_rows.group_by(Some), now.property_rows.group_by(Some));
        let changed: BTreeSet<u64> = a.keys().chain(b.keys()).filter(|id| a.get(id) != b.get(id)).copied().collect();
        let of = |(id, holder): (&u64, &RowOf)| match holder {
            RowOf::Page(page) => self.page(*page),
            RowOf::Item(page, _) => self.page(*page).or_else(|| was.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == *id).and_then(|s| self.symbol_rows(*page, s))),
            RowOf::Data(Owner::Device(tag)) => self.device(tag),
            RowOf::Data(Owner::Cable(tag)) => self.cable(tag),
            RowOf::Project => None,
        };
        let new_row = || now.devices.keys().filter(|tag| !was.devices.contains_key(tag.as_str())).find_map(|tag| self.device(tag));
        on_pages.or_else(new_row).or_else(|| rows_of(was, &changed).iter().flat_map(|(id, all)| all.iter().map(move |h| (id, h))).find_map(of))
    }

    /// The pages of `prj` on which nothing may be drawn: what a change of many pages leaves out.
    pub fn shut_pages(&self, prj: &Project) -> BTreeSet<u64> {
        prj.pages.iter().map(|p| p.id).filter(|id| self.page(*id).is_some()).collect()
    }

    /// Why the data of the device or cable of the symbol `s` may not change.
    pub fn data_of(&self, s: &SymbolInst) -> Option<&str> {
        match owner_of_symbol(s)? {
            Owner::Device(tag) => self.device(&tag),
            Owner::Cable(tag) => self.cable(&tag),
        }
    }

    /// Why nothing of the item `id` of the page `page` may change; none when some edit of it is accepted: on a page that
    /// is read only the texts of a symbol, the data of its device or cable, or the harness of a wire.
    /// The label and the text of a further placement are those of its function, which the caller asks about.
    pub fn item(&self, page: &Page, id: u64) -> Option<&str> {
        let why = self.page(page.id)?;
        let cable = |tag: &str| !tag.is_empty() && self.cable(tag).is_none();
        let open = if let Some(s) = page.symbols.iter().find(|s| s.id == id) {
            self.texts(page.id, s).is_none() || !s.tag.is_empty() && self.data_of(s).is_none()
        } else if let Some(w) = page.wires.iter().find(|w| w.id == id) {
            self.whole("harnesses").is_none() || cable(&w.cable)
        } else {
            cables_of(page).any(|(item, tag)| item == id && cable(tag))
        };
        (!open).then_some(why)
    }
}

impl Judge<'_> {
    /// Why the cables may not be renamed or deleted that data of the whole project names.
    fn named_cables(&self) -> BTreeMap<&str, String> {
        let (prj, mut out) = (self.was.prj, BTreeMap::new());
        if let Err(e) = self.project("plc") {
            prj.plc.connections.iter().for_each(|c| _ = out.entry(c.cable.as_str()).or_insert_with(|| e.clone()));
        }
        if let Err(e) = self.project("field") {
            let named = prj.field.routes.iter().map(|r| r.cable.as_str()).chain(prj.field.accessories.iter().map(|a| a.cable.as_str()));
            named.for_each(|tag| _ = out.entry(tag).or_insert_with(|| e.clone()));
        }
        out
    }

    /// Why the cables may not be deleted for what else that changes: what is theirs on pages nothing may be drawn on, and
    /// the harnesses they are lines of.
    fn bound_cables(&self) -> BTreeMap<&str, String> {
        let mut out = BTreeMap::new();
        for p in &self.was.prj.pages {
            let Err(e) = self.page(&self.pages, p.id) else { continue };
            let symbols = p.symbols.iter().filter(|s| s.is_cable_symbol()).map(|s| s.tag.as_str());
            cables_of(p).map(|(_, tag)| tag).chain(symbols).for_each(|tag| _ = out.entry(tag).or_insert_with(|| e.clone()));
        }
        if let Err(e) = self.project("harnesses") {
            let lines: HashSet<u64> = self.was.prj.harnesses.iter().flat_map(|h| h.lines.iter().copied()).collect();
            self.was.prj.cables.iter().filter(|c| lines.contains(&c.id)).for_each(|c| _ = out.entry(c.tag.as_str()).or_insert_with(|| e.clone()));
        }
        out
    }
}

/// The placements of the symbol `key` that a change of all of them leaves out for `limits`: how many, and why the first of
/// them stays. Those on released and generated pages stay for that and are not counted.
pub fn kept_symbols(prj: &Project, key: &str, limits: &[impl std::ops::Deref<Target = ReadOnly>]) -> Option<(usize, String)> {
    let key = crate::symlib::library_key(key);
    let mut out: Option<(usize, String)> = None;
    for p in prj.pages.iter().filter(|p| prj.page_editable(p)) {
        let Some(why) = limits.iter().find_map(|l| l.page(p.id)) else { continue };
        let n = p.symbols.iter().filter(|s| s.library_key() == key).count();
        if n > 0 {
            out.get_or_insert_with(|| (0, why.to_string())).0 += n;
        }
    }
    out
}

/// The outdated macro boxes of the macro `name` (of every one without) that an update leaves out for `limits`: their ids, how
/// many they are and why the first of them stays. An update draws the content of a box anew, which also changes the cores that end
/// at its symbols and the harnesses of its wires, or changes it in place, if its macro has parameters: it is tried for each box
/// the pages leave open. With [`PROJECT`] among the
/// ids the macros the project keeps may not change either.
pub fn kept_boxes(prj: &Project, lib: &MacroLibrary, name: Option<&str>, limits: &[impl std::ops::Deref<Target = ReadOnly>]) -> (BTreeSet<u64>, Option<(usize, String)>) {
    if limits.is_empty() {
        return Default::default();
    }
    let (mut ids, mut told) = (BTreeSet::new(), None);
    for (at, b) in macro_boxes::all(prj) {
        let page = &prj.pages[at];
        if name.is_some_and(|n| b.name != n) || macro_boxes::state(prj, lib, b) != macro_boxes::State::Outdated || !prj.page_editable(page) {
            continue;
        }
        let in_place = macro_boxes::in_place(prj, lib, b);
        let drawn = |l: &ReadOnly| if in_place { l.page(page.id).map(str::to_string) } else { l.redraws(prj, page, &macro_boxes::live_items(page, b)).map(str::to_string) };
        let tried = || {
            let now = macro_boxes::updated(prj, lib, at, b)?;
            limits.iter().find_map(|l| l.reached(prj, &now).or_else(|| l.rewrites(prj, &now).filter(|_| in_place)).map(str::to_string))
        };
        let Some(why) = limits.iter().find_map(|l| drawn(l)).or_else(tried) else { continue };
        ids.insert(b.id);
        told.get_or_insert((0, why)).0 += 1;
    }
    // One the standards of the project decide on is not taken from the library.
    let newer = |k: &crate::macros::Macro| {
        name.is_none_or(|n| k.name == n) && crate::macros::of_standards(prj, &k.name).is_none() && lib.get(&k.name).is_some_and(|m| crate::macros::as_kept(m) != *k)
    };
    // An update also brings the macros a configuration can contain and the project lacks.
    let lacks = || prj.configuration.instances.iter().flat_map(|i| instances::missing(prj, i)).any(|n| lib.get(&n).is_some());
    if limits.iter().any(|l| l.macros().is_some()) && (prj.component_classes.iter().any(|k| newer(k)) || lacks()) {
        ids.insert(PROJECT);
    }
    (ids, told)
}

#[cfg(test)]
mod tests;
