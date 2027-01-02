//! What the panes of terminal strips, plugs and PLC cards may not change: the data of a strip or card belongs to its
//! device, the order and the levels of its terminals are drawn on the pages, their designations are texts.

use super::*;
use crate::model::plc_hw::bindings;
use crate::sort_key;
use crate::strips::{self, Terminal};
use crate::{panel, plc};

/// A symbol by the position of its page and its own there.
type Place = (usize, usize);

fn places(list: &[Terminal]) -> Vec<Place> {
    list.iter().map(|t| (t.page, t.sym)).collect()
}

impl ReadOnly {
    fn shut(&self, prj: &Project, place: Place) -> Option<&str> {
        self.page(prj.pages[place.0].id)
    }

    /// Why the texts of the symbol at `place` ([`Terminal::page`] and [`Terminal::sym`]) may not change.
    pub fn texts_at(&self, prj: &Project, (page, sym): Place) -> Option<&str> {
        self.texts(prj.pages[page].id, &prj.pages[page].symbols[sym])
    }

    /// Why the designation of the terminal `t` may not change.
    pub fn terminal(&self, prj: &Project, t: &Terminal) -> Option<&str> {
        self.texts_at(prj, (t.page, t.sym))
    }

    /// Why the terminal `t` may not be opened or closed, get its sides swapped, become a main terminal or an ordinary one, or its area get another part.
    pub fn terminal_state(&self, prj: &Project, t: &Terminal) -> Option<&str> {
        self.shut(prj, (t.page, t.sym))
    }

    /// Why the level of the terminal `t` of the strip `list` may not change, which others drawn as the same terminal get too.
    pub fn level(&self, prj: &Project, list: &[Terminal], t: &Terminal) -> Option<&str> {
        strips::level_symbols(list, t).into_iter().find_map(|at| self.shut(prj, at))
    }

    /// Why the spare terminals of `strip` may not change: a strip placed with the length of its blocks follows them.
    pub fn spares(&self, prj: &Project, strip: &str) -> Option<&str> {
        self.device(strip).or_else(|| self.layout().filter(|_| panel::follows_blocks(prj, strip)))
    }

    /// Why each of the terminals or pins `list` (in their order) may not get another place among them, those with the same
    /// number in `units` together: they get a new key each, and so do those without one.
    pub fn moves(&self, prj: &Project, list: &[Place], units: &[usize]) -> Vec<Option<&str>> {
        let shut: Vec<Option<&str>> = list.iter().map(|at| self.shut(prj, *at)).collect();
        if shut.iter().all(Option::is_none) {
            return shut;
        }
        let keys: Vec<&str> = list.iter().map(|&(page, sym)| prj.pages[page].symbols[sym].sort_key.as_str()).collect();
        // Keys that are not in order are all given anew.
        let in_order = |unit: Option<usize>| {
            let kept: Vec<&str> = keys.iter().zip(units).filter(|(k, u)| !k.is_empty() && Some(**u) != unit).map(|(k, _)| *k).collect();
            kept.iter().all(|k| sort_key::valid(k)) && kept.windows(2).all(|w| w[0] < w[1])
        };
        let all_in_order = in_order(None);
        let written = |unit: usize, i: usize, anew: bool| anew || units[i] == unit || keys[i].is_empty();
        let mut known: BTreeMap<usize, Option<&str>> = BTreeMap::new();
        units
            .iter()
            .map(|&unit| {
                *known.entry(unit).or_insert_with(|| {
                    let anew = !all_in_order && !in_order(Some(unit));
                    shut.iter().enumerate().filter(|(i, _)| written(unit, *i, anew)).find_map(|(_, why)| *why)
                })
            })
            .collect()
    }

    /// [`ReadOnly::moves`] for the terminals `list` of `strip`: a block moves with all its levels.
    pub fn moves_terminals(&self, prj: &Project, strip: &str, list: &[Terminal]) -> Vec<Option<&str>> {
        let blocks = strips::order_blocks(prj, strip, list);
        let units: Vec<usize> = list.iter().map(|t| blocks.iter().position(|b| b.contains(&t.label)).unwrap_or(blocks.len())).collect();
        self.moves(prj, &places(list), &units)
    }

    /// Why the terminals or pins `list` may not go back to the order of their designations: their keys go.
    pub fn sorts(&self, prj: &Project, list: &[Place]) -> Option<&str> {
        list.iter().filter(|&&(page, sym)| !prj.pages[page].symbols[sym].sort_key.is_empty()).find_map(|at| self.shut(prj, *at))
    }

    /// [`ReadOnly::sorts`] for the terminals `list` of `strip`, whose settings are made with it.
    pub fn sorts_strip(&self, prj: &Project, strip: &str, list: &[Terminal]) -> Option<&str> {
        self.sorts(prj, &places(list)).or_else(|| self.device(strip).filter(|_| !prj.strips.contains_key(strip)))
    }

    /// Why the terminals of `strip` may not be numbered 1 … n: those without a key among others with one get it first. Those
    /// on no page yet are counted too, and belong to no section.
    pub fn renumbers(&self, prj: &Project, strip: &str) -> Option<&str> {
        let list = strips::all_terminals(prj, strip);
        let placed = |t: &&Terminal| t.page != strips::OFF_PAGE;
        let keyless = |t: &&Terminal| strips::symbol_of(prj, t).sort_key.is_empty();
        let some_keyed = !list.iter().all(|t| keyless(&t));
        let pinned = list.iter().filter(placed).filter(keyless).filter(|_| some_keyed).find_map(|t| self.shut(prj, (t.page, t.sym)));
        pinned.or_else(|| strips::renumbered(&list).into_iter().map(|(i, _)| &list[i]).filter(placed).find_map(|t| self.texts_at(prj, (t.page, t.sym))))
    }

    /// Why the address and the texts of the PLC point of the symbol `id` may not change; `channel`: of that channel of it,
    /// which other symbols may show too.
    pub fn plc_point(&self, prj: &Project, id: u64, channel: Option<usize>) -> Option<&str> {
        match channel {
            Some(index) => bindings::references(prj, id, index).into_iter().find_map(|(page, sym, _)| self.texts_at(prj, (page, sym))),
            None => prj.pages.iter().find_map(|p| p.symbols.iter().find(|s| s.id == id).map(|s| self.texts(p.id, s)))?,
        }
    }

    /// Why the symbolic address of the PLC point may not change ([`ReadOnly::plc_point`]).
    pub fn plc_symbolic(&self, prj: &Project, id: u64, channel: Option<usize>) -> Option<&str> {
        match channel {
            Some(_) => self.plc_point(prj, id, channel),
            None => prj.pages.iter().find_map(|p| p.symbols.iter().find(|s| s.id == id).map(|s| self.symbol_rows(p.id, s)))?,
        }
    }

    /// Why the station with the id `station` may not be removed: its cards leave it.
    pub fn station(&self, prj: &Project, station: u64) -> Option<&str> {
        self.plc().or_else(|| prj.plc_cards.iter().filter(|(_, c)| station != 0 && c.station == station).find_map(|(card, _)| self.device(card)))
    }

    /// Why the rack with the id `rack` may not be removed: its cards leave it.
    pub fn rack(&self, prj: &Project, rack: u64) -> Option<&str> {
        self.plc().or_else(|| prj.plc_cards.iter().filter(|(_, c)| rack != 0 && c.rack == rack).find_map(|(card, _)| self.device(card)))
    }

    /// Why the card `card` may not be readdressed as it is set.
    pub fn readdresses(&self, prj: &Project, card: &str) -> Option<&str> {
        // With all of its points kept there is nothing to try.
        let mut points = prj.pages.iter().flat_map(|p| p.symbols.iter().filter(|s| s.tag == card).map(|s| self.texts(p.id, s)));
        if let Some(Some(why)) = points.next().filter(|_| points.all(|why| why.is_some())) {
            return Some(why);
        }
        self.addresses(prj, card, |next| _ = plc::readdress(next, card))
    }

    /// Why the start bytes of the card `card` may not change, whose points get the addresses from there.
    pub fn starts(&self, prj: &Project, card: &str) -> Option<&str> {
        let mut data = prj.plc_cards.get(card).cloned().unwrap_or_default();
        data.start_byte = data.start_byte.wrapping_add(1);
        data.output_byte = data.output_byte.map(|b| b.wrapping_add(1));
        self.device(card).or_else(|| self.addresses(prj, card, |next| _ = plc::set_card(next, card, data)))
    }

    /// Why `change` may not give the points of the card `card` other addresses; it is tried only where one is kept.
    fn addresses(&self, prj: &Project, card: &str, change: impl FnOnce(&mut Project)) -> Option<&str> {
        let kept: Vec<(Place, &str)> = prj.pages.iter().enumerate().flat_map(|(pi, p)| p.symbols.iter().enumerate().filter(|(_, s)| s.tag == card).filter_map(move |(si, s)| Some(((pi, si), self.texts(p.id, s)?)))).collect();
        if kept.is_empty() {
            return None;
        }
        let mut next = prj.clone();
        change(&mut next);
        kept.into_iter().find(|((page, sym), _)| prj.pages[*page].symbols[*sym] != next.pages[*page].symbols[*sym]).map(|(_, why)| why)
    }
}
