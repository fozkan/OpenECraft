//! The keys of the symbols made of the blocks of a DXF or DWG drawing. Up to version 0.1.8 the import
//! left out the prefix of user symbols (`dxf_demo`, #2156), without which nothing finds a symbol again:
//! [`Project::repair_dxf_keys`] gives those of older files, and all that names them, their key of today.

use super::inputs::placed_as;
use super::{library_key, PREFIX};
use crate::model::macros::Macro;
use crate::model::ops::Clip;
use crate::model::options::Item;
use crate::model::standards::GENERAL;
use crate::model::symlib::{SymbolList, UserSymbol};
use crate::model::{Page, PageList, Project, SymbolInst};
use openecraft_parts::Part;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// How the keys of older files start. No shipped symbol has such a key.
const OLD: &str = "dxf_";
/// How they start now: a key of [`super::new_key`] holds no second colon, so no symbol a user drew has it.
const NEW: &str = "dxf:";
const SYMBOL: &str = "symbol";

/// The key of the symbol of the block `name`.
pub fn block_key(name: &str) -> String {
    let slug: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    format!("{PREFIX}{NEW}{slug}")
}

/// The key of today of a key of older files; `None` for any other key.
fn renewed(key: &str) -> Option<String> {
    key.strip_prefix(OLD).map(|rest| format!("{PREFIX}{NEW}{rest}"))
}

/// The keys the symbols of a project have now.
struct Keys {
    renamed: BTreeMap<String, String>,
    /// The definitions under a key of today: a file saved in parts, or merged by git, may still name
    /// one by its older key.
    held: BTreeSet<String>,
}

impl Keys {
    fn of(&self, key: &str) -> Option<String> {
        let old = library_key(key);
        let new = renewed(old)?;
        self.renamed.get(old).cloned().or_else(|| self.held.contains(&new).then_some(new))
    }

    fn fix(&self, key: &mut String) {
        if let Some(new) = self.of(key) {
            *key = placed_as(&new, key);
        }
    }

    fn names(&self, symbols: &[SymbolInst]) -> bool {
        symbols.iter().any(|s| self.of(&s.sym).is_some())
    }

    /// Whether the page places one of the symbols, also in an inactive option.
    fn on_page(&self, pg: &Page) -> bool {
        self.names(&pg.symbols) || pg.switched_off.iter().any(|x| self.names(x.item.symbols()))
    }

    fn fix_page(&self, pg: &mut Page) {
        let off = pg.switched_off.iter_mut().flat_map(|x| x.item.symbols_mut());
        pg.symbols.iter_mut().chain(off).for_each(|s| self.fix(&mut s.sym));
    }

    /// The pages of a revision; a list without such a symbol stays shared.
    fn fix_pages(&self, pages: &mut Arc<PageList>) {
        if pages.iter().any(|pg| self.on_page(pg)) {
            Arc::make_mut(pages).iter_mut().filter(|pg| self.on_page(pg)).for_each(|pg| self.fix_page(pg));
        }
    }

    fn fix_clip(&self, clip: &mut Clip) {
        clip.symbols.iter_mut().for_each(|s| self.fix(&mut s.sym));
        clip.parts.iter_mut().for_each(|p| self.fix_part(p));
    }

    fn on_part(&self, p: &Part) -> bool {
        [&p.symbol, &p.plan_symbol].into_iter().chain(p.functions.iter().map(|f| &f.symbol)).any(|s| self.of(s).is_some())
    }

    fn fix_part(&self, p: &mut Part) {
        self.fix(&mut p.symbol);
        self.fix(&mut p.plan_symbol);
        p.functions.iter_mut().for_each(|f| self.fix(&mut f.symbol));
    }
}

fn lists(prj: &Project) -> impl Iterator<Item = &SymbolList> {
    std::iter::once(&prj.symbols).chain(prj.standards.libraries.values().map(|l| &l.symbol))
}

fn clips(m: &Macro) -> impl Iterator<Item = &Clip> {
    std::iter::once(&m.clip).chain(m.variants.iter().map(|v| &v.clip)).chain(m.representations.iter().map(|r| &r.clip))
}

fn move_key<V>(map: &mut BTreeMap<String, V>, old: &str, new: &str) {
    if let Some(v) = map.remove(old) {
        map.entry(new.to_string()).or_insert(v);
    }
}

/// Gives the symbol `old` of the project `prj`, in General and in its standards, its key of today, or that key with
/// a number when another symbol has it; an equal symbol that has it stands for both. The hidden ID goes along.
fn rename(prj: &mut Project, old: &str, base: &str) -> String {
    let same = |u: &UserSymbol, had: &UserSymbol| UserSymbol { key: had.key.clone(), sort_key: had.sort_key.clone(), ..u.clone() } == *had;
    let free = |new: &str| {
        lists(prj).all(|l| l.iter().find(|u| u.key == new).is_none_or(|had| l.iter().any(|u| u.key == old && same(u, had))))
    };
    let new = std::iter::once(base.to_string()).chain((2..).map(|n| format!("{base}_{n}"))).find(|k| free(k)).unwrap_or_default();
    let holders: Vec<String> = std::iter::once(GENERAL.to_string()).chain(prj.standards.libraries.keys().filter(|s| *s != GENERAL).cloned()).collect();
    for standard in holders {
        let id = prj.standard_library_id(&standard, SYMBOL, old);
        let general = standard == GENERAL;
        let Some(list) = (if general { Some(&mut prj.symbols) } else { prj.standards.libraries.get_mut(&standard).map(|l| &mut l.symbol) }) else { continue };
        if !list.iter().any(|u| u.key == old) {
            continue;
        }
        let had = list.iter().any(|u| u.key == new);
        if had {
            list.retain(|u| u.key != old);
        } else {
            list.iter_mut().filter(|u| u.key == old).for_each(|u| u.key.clone_from(&new));
        }
        let ids = if general { &mut prj.library_ids } else { prj.standards.ids.entry(standard).or_default() }.entry(SYMBOL.into()).or_default();
        ids.remove(old);
        if !had {
            ids.insert(new.clone(), id);
        }
    }
    new
}

impl Project {
    /// Gives the symbols that a DXF or DWG import of an older version left without the prefix of user symbols their
    /// key of today and puts it in place of the older one wherever the project names a symbol: on the pages, in
    /// inactive options, revisions, page templates and macros, for parts, function definitions, property arrangements
    /// and pins. A pure function of the project; one without such symbols stays as it is.
    pub fn repair_dxf_keys(&mut self) {
        self.renew_dxf_keys();
    }

    /// [`Project::repair_dxf_keys`]; the keys it gave, none for a project without such symbols.
    fn renew_dxf_keys(&mut self) -> Option<Keys> {
        let old = |p: &Project| lists(p).flat_map(|l| l.iter()).any(|u| u.key.starts_with(OLD));
        // A revision keeps its project with the symbols of its own, which this one may not have any more: its pages follow
        // that project. A repaired one stays shared, so that a save does not take its snapshot again.
        for r in self.revisions.iter_mut().filter(|r| old(&r.project.0)) {
            if let Some(keys) = Arc::make_mut(&mut r.project.0).renew_dxf_keys() {
                keys.fix_pages(&mut r.pages.0);
            }
        }
        for b in self.baselines.iter_mut().filter(|b| old(&b.project.0)) {
            Arc::make_mut(&mut b.project.0).renew_dxf_keys();
        }
        let held = |u: &UserSymbol| u.key.strip_prefix(PREFIX).is_some_and(|k| k.starts_with(NEW));
        if !old(self) && !lists(self).flat_map(|l| l.iter()).any(held) {
            return None;
        }
        let old: BTreeSet<String> = lists(self).flat_map(|l| l.iter()).map(|u| u.key.clone()).filter(|k| k.starts_with(OLD)).collect();
        let renamed: BTreeMap<String, String> = old.into_iter().filter_map(|old| renewed(&old).map(|base| (rename(self, &old, &base), old))).map(|(new, old)| (old, new)).collect();
        let held = lists(self).flat_map(|l| l.iter()).map(|u| u.key.clone()).collect();
        let keys = Keys { renamed, held };

        self.whole_pages_mut_if(|pg| keys.on_page(pg)).for_each(|pg| keys.fix_page(pg));
        for parked in &mut self.model_options.lost {
            match &mut parked.item {
                Item::Page(pg) => keys.fix_page(pg),
                item => item.symbols_mut().iter_mut().for_each(|s| keys.fix(&mut s.sym)),
            }
        }
        self.revisions.iter_mut().for_each(|r| keys.fix_pages(&mut r.pages.0));
        let libraries = &mut self.standards.libraries;
        for list in std::iter::once(&mut self.symbols).chain(libraries.values_mut().map(|l| &mut l.symbol)) {
            if list.iter().any(|u| keys.of(&u.based_on).is_some()) {
                list.iter_mut().for_each(|u| keys.fix(&mut u.based_on));
            }
        }
        self.page_templates.iter_mut().chain(libraries.values_mut().flat_map(|l| l.page_template.iter_mut())).for_each(|t| keys.fix_clip(&mut t.content));
        for m in self.component_classes.iter_mut().filter(|m| clips(m).any(|c| keys.names(&c.symbols) || c.parts.iter().any(|p| keys.on_part(p)))) {
            let m = m.make_mut();
            std::iter::once(&mut m.clip).chain(m.variants.iter_mut().map(|v| &mut v.clip)).chain(m.representations.iter_mut().map(|r| &mut r.clip)).for_each(|c| keys.fix_clip(c));
        }
        for p in &mut self.parts {
            keys.fix_part(p);
        }
        self.property_db.functions.iter_mut().for_each(|f| keys.fix(&mut f.symbol));
        for (old, new) in &keys.renamed {
            move_key(&mut self.property_db.symbol_schemes, old, new);
            if let Some(pins) = self.standards.pins.get_mut(SYMBOL) {
                move_key(pins, old, new);
            }
        }
        Some(keys)
    }
}

impl Clip {
    /// Whether the clip places a symbol by a key of an older DXF import ([`Clip::repair_dxf_keys`]).
    pub fn has_old_dxf_keys(&self) -> bool {
        self.symbols.iter().any(|s| s.sym.starts_with(OLD))
    }

    /// Names the symbols of an older DXF import as the project `prj` has them ([`Project::repair_dxf_keys`]): a macro or
    /// clip of that time holds their keys but not their definitions.
    pub fn repair_dxf_keys(&mut self, prj: &Project) {
        Keys { renamed: BTreeMap::new(), held: lists(prj).flat_map(|l| l.iter()).map(|u| u.key.clone()).collect() }.fix_clip(self);
    }
}

#[cfg(test)]
mod tests;
