//! The wires and symbols of a page by place, by ID and by tag, for what asks for them once per symbol or
//! wire: drawing a page would read the whole page for each of them otherwise. The lookups of the last pages
//! asked for are kept on each thread until their page or the symbol definitions change; each part is made when first used.

use super::{Page, Project, SymbolInst, Wire};
use crate::geom::R;
use crate::symlib::Symbols;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Weak};

/// Side of the squares the boxes are sorted into, mm.
const CELL: f32 = 10.0;
/// A box over more squares than this is looked at in every search.
const MOST_CELLS: i64 = 1024;

/// Boxes by the squares they touch.
#[derive(Default)]
struct Grid {
    cells: HashMap<(i64, i64), Vec<usize>>,
    /// Those over very many squares or without a proper box.
    everywhere: Vec<usize>,
    len: usize,
}

/// The first and last square of a box in each direction; none for a box over very many or without an extent.
fn cells(r: &R) -> Option<[i64; 4]> {
    let sides = [r.min.x, r.max.x, r.min.y, r.max.y];
    if !sides.iter().all(|v| v.is_finite() && v.abs() < 1e7) || r.min.x > r.max.x || r.min.y > r.max.y {
        return None;
    }
    let at = sides.map(|v| (v / CELL).floor() as i64);
    ((at[1] - at[0] + 1) * (at[3] - at[2] + 1) <= MOST_CELLS).then_some(at)
}

impl Grid {
    fn new(boxes: impl Iterator<Item = R>) -> Grid {
        let mut grid = Grid::default();
        for (i, r) in boxes.enumerate() {
            grid.len = i + 1;
            match cells(&r) {
                Some([x0, x1, y0, y1]) => (x0..=x1).for_each(|x| (y0..=y1).for_each(|y| grid.cells.entry((x, y)).or_default().push(i))),
                None => grid.everywhere.push(i),
            }
        }
        grid
    }

    /// The boxes that may overlap `r`, in their order.
    fn near(&self, r: &R) -> Vec<usize> {
        let Some([x0, x1, y0, y1]) = cells(r) else { return (0..self.len).collect() };
        let mut out = self.everywhere.clone();
        (x0..=x1).for_each(|x| (y0..=y1).for_each(|y| out.extend(self.cells.get(&(x, y)).into_iter().flatten())));
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// The pages whose lookup a thread keeps: a drawing asks for its own page and those its devices are on in turn.
const KEPT: usize = 32;

struct Kept {
    page: Weak<Page>,
    symbols: Symbols,
    wires_at: OnceCell<Grid>,
    symbols_at: OnceCell<(Grid, Vec<Option<R>>)>,
    wire_ids: OnceCell<HashMap<u64, usize>>,
    tags: OnceCell<HashMap<String, Vec<usize>>>,
}

thread_local! {
    /// The page asked for last at the end.
    static LAST: RefCell<Vec<Rc<Kept>>> = const { RefCell::new(Vec::new()) };
}

/// The wires and symbols of one page ([`of`]).
pub struct Lookup<'a> {
    page: &'a Page,
    kept: Rc<Kept>,
}

/// The lookup of the page of index `page_i`.
pub fn of(prj: &Project, page_i: usize) -> Lookup<'_> {
    let page = &prj.pages.as_arcs()[page_i];
    let symbols = prj.symbol_table();
    // A page is recognised by its address: the weak reference keeps it taken and makes every write move the page.
    let kept = LAST.with_borrow_mut(|last| {
        let at = last.iter().rposition(|k| std::ptr::eq(k.page.as_ptr(), Arc::as_ptr(page)) && k.symbols.same_snapshot(&symbols));
        let kept = at.map(|i| last.remove(i)).unwrap_or_else(|| {
            last.retain(|k| k.page.strong_count() > 0 && k.symbols.same_snapshot(&symbols));
            last.drain(..(last.len() + 1).saturating_sub(KEPT));
            Rc::new(Kept { page: Arc::downgrade(page), symbols, wires_at: OnceCell::new(), symbols_at: OnceCell::new(), wire_ids: OnceCell::new(), tags: OnceCell::new() })
        });
        last.push(kept.clone());
        kept
    });
    Lookup { page, kept }
}

impl<'a> Lookup<'a> {
    /// The wires of the page that may run through `r`, in the order of the page: all that do and some beside it.
    pub fn wires_near(&self, r: &R) -> impl Iterator<Item = &'a Wire> + use<'a> {
        let page = self.page;
        let boxes = || {
            page.wires.iter().map(|w| {
                let mut r = R::from_points(w.a, w.b);
                w.sheet_segments().for_each(|(a, b)| {
                    r.extend(a);
                    r.extend(b);
                });
                r
            })
        };
        // The tolerance of the tests that follow.
        let near = self.kept.wires_at.get_or_init(|| Grid::new(boxes())).near(&r.expand(0.05));
        near.into_iter().map(|i| &page.wires[i])
    }

    /// The symbols of the page whose bounds overlap `r`, with these, in the order of the page.
    pub fn symbols_in(&self, r: &R) -> impl Iterator<Item = (&'a SymbolInst, R)> + use<'a> {
        let (page, r) = (self.page, *r);
        let (grid, bounds) = self.kept.symbols_at.get_or_init(|| {
            let bounds: Vec<Option<R>> = page.symbols.iter().map(|s| Some(s.bounds(&*self.kept.symbols.get(&s.sym)?))).collect();
            (Grid::new(bounds.iter().map(|b| b.unwrap_or(R::nothing()))), bounds)
        });
        let near: Vec<(usize, R)> = grid.near(&r.expand(0.05)).into_iter().filter_map(|i| Some((i, bounds[i].filter(|b| b.overlaps(&r))?))).collect();
        near.into_iter().map(|(i, b)| (&page.symbols[i], b))
    }

    /// The first wire of the page with this ID.
    pub fn wire(&self, id: u64) -> Option<&'a Wire> {
        let ids = self.kept.wire_ids.get_or_init(|| {
            let mut ids = HashMap::with_capacity(self.page.wires.len());
            self.page.wires.iter().enumerate().for_each(|(i, w)| {
                ids.entry(w.id).or_insert(i);
            });
            ids
        });
        ids.get(&id).map(|i| &self.page.wires[*i])
    }

    /// The places in the page's list of the symbols with this tag, in their order.
    pub fn tagged(&self, tag: &str) -> Vec<usize> {
        let tags = self.kept.tags.get_or_init(|| {
            let mut tags: HashMap<String, Vec<usize>> = HashMap::new();
            for (i, s) in self.page.symbols.iter().enumerate() {
                match tags.get_mut(&s.tag) {
                    Some(at) => at.push(i),
                    None => _ = tags.insert(s.tag.clone(), vec![i]),
                }
            }
            tags
        });
        tags.get(tag).cloned().unwrap_or_default()
    }
}

/// From this many symbols on, [`tagged`] looks them up by their tag.
const MANY: usize = 200;

/// The symbols of a page with the tag `tag` (all without one), with their places in its list: a page with many is
/// looked up, one with few read.
pub fn tagged<'a>(prj: &'a Project, page_i: usize, tag: Option<&str>) -> Vec<(usize, &'a SymbolInst)> {
    let symbols = &prj.pages[page_i].symbols;
    match tag {
        Some(tag) if symbols.len() >= MANY => of(prj, page_i).tagged(tag).into_iter().map(|i| (i, &symbols[i])).collect(),
        _ => symbols.iter().enumerate().filter(|(_, s)| tag.is_none_or(|t| s.tag == t)).collect(),
    }
}

#[cfg(test)]
mod tests;
