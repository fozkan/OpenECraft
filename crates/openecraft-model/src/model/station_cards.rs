//! The cards of a PLC station as its head shows them, in the order of the rack tables.

use super::{natural_cmp, plc_hw::Station, PlcCard, Project};
use std::cmp::Ordering;

/// The order of two cards of one rack: those with a sort key by it, then the others by slot and tag.
fn in_rack(a: (&str, &PlcCard), b: (&str, &PlcCard)) -> Ordering {
    let slot = |c: &PlcCard| c.slot.trim().parse().unwrap_or(u32::MAX);
    (a.1.sort_key.is_empty(), &a.1.sort_key, slot(a.1)).cmp(&(b.1.sort_key.is_empty(), &b.1.sort_key, slot(b.1))).then_with(|| natural_cmp(a.0, b.0))
}

impl Project {
    /// The device tags of what a PLC module is plugged together with. At the head of a station, its CPU or bus coupler:
    /// its cards by rack, those on no rack last; at a card: the head of its station. Empty for another device.
    pub fn station_modules(&self, tag: &str) -> Vec<&str> {
        let mut tags = Vec::new();
        let mut is_head = false;
        for st in &self.plc.stations {
            if self.is_head(st, tag) {
                is_head = true;
                tags.extend(self.cards_beside_head(st));
            }
        }
        if !is_head {
            if let Some(st) = self.plc_cards.get(tag).and_then(|c| self.plc.station_by_id(c.station)) {
                if !st.tag.is_empty() {
                    tags.push(&*st.tag);
                } else {
                    tags.extend(self.plc_cards.iter().map(|(t, _)| t.as_str()).filter(|t| self.is_head(st, t)));
                }
            }
        }
        tags
    }

    /// The device tag of the station names its head; without one the card with the CPU is it.
    fn is_head(&self, st: &Station, tag: &str) -> bool {
        if !st.tag.is_empty() { *st.tag == *tag } else { self.plc_cards.get(tag).is_some_and(|c| c.cpu && st.id != 0 && c.station == st.id) }
    }

    fn cards_beside_head<'a>(&'a self, st: &Station) -> Vec<&'a str> {
        let rack = |c: &PlcCard| st.racks.iter().position(|r| r.id == c.rack && r.id != 0).unwrap_or(usize::MAX);
        let mut cards: Vec<(&str, &PlcCard)> = self.plc_cards.iter().map(|(t, c)| (t.as_str(), c))
            .filter(|(t, c)| st.id != 0 && c.station == st.id && !self.is_head(st, t)).collect();
        cards.sort_by(|a, b| rack(a.1).cmp(&rack(b.1)).then_with(|| in_rack(*a, *b)));
        cards.into_iter().map(|(t, _)| t).collect()
    }
}
