//! The texts of a part per language and its prices per currency (roadmap 4.4). [`Part::shown`] is the
//! part as a project puts it out: its texts in the language of the project, its price from the list
//! of the chosen currency. No price is ever converted: a part without one in that currency has none.

use crate::Part;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The price of a part in one currency.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListPrice {
    pub price: f32,
    /// The price refers to this many units.
    pub price_unit: u32,
}

impl Default for ListPrice {
    fn default() -> Self {
        ListPrice { price: 0.0, price_unit: 1 }
    }
}

/// The key of `texts` for the language `lang`: the code itself, else one of the same language (`de`
/// finds `de-ch` and the reverse).
fn language_key<'a>(texts: &'a BTreeMap<String, String>, lang: &str) -> Option<&'a String> {
    let primary = |c: &str| c.split(['-', '_']).next().unwrap_or(c).to_ascii_lowercase();
    let filled = || texts.iter().filter(|(_, t)| !t.trim().is_empty()).map(|(k, _)| k);
    filled().find(|k| k.eq_ignore_ascii_case(lang)).or_else(|| filled().find(|k| primary(k) == primary(lang)))
}

/// The text of `texts` for the language `lang`; none when the part has no text of its own in it.
pub fn text_in<'a>(texts: &'a BTreeMap<String, String>, lang: &str) -> Option<&'a str> {
    language_key(texts, lang).map(|k| texts[k].as_str())
}

fn in_language<'a>(text: &'a str, texts: &'a BTreeMap<String, String>, lang: &str) -> &'a str {
    text_in(texts, lang).unwrap_or(text)
}

impl Part {
    /// The description in the language `lang`; without one the description of the part.
    pub fn description_in(&self, lang: &str) -> &str {
        in_language(&self.description, &self.descriptions, lang)
    }

    /// The note in the language `lang`; without one the note of the part.
    pub fn note_in(&self, lang: &str) -> &str {
        in_language(&self.note, &self.notes, lang)
    }

    /// Sets the description [`Part::description_in`] shows for `lang`.
    pub fn set_description_in(&mut self, lang: &str, text: &str) {
        match language_key(&self.descriptions, lang).cloned() {
            Some(k) => drop(self.descriptions.insert(k, text.to_string())),
            None => self.description = text.to_string(),
        }
    }

    /// Makes the texts in `lang` (without one those of the language `source`) the only ones of the part.
    pub fn take_language(&mut self, lang: &str, source: &str) {
        self.description = in_language(self.description_in(source), &self.descriptions, lang).to_string();
        self.note = in_language(self.note_in(source), &self.notes, lang).to_string();
        self.descriptions.clear();
        self.notes.clear();
    }

    /// The price in `currency`, from the price of the part or the list of that currency; none
    /// when the part has no price in it.
    pub fn price_in(&self, currency: &str) -> Option<ListPrice> {
        let same = |c: &str| c.trim().eq_ignore_ascii_case(currency.trim());
        let own = ListPrice { price: self.price, price_unit: self.price_unit };
        let listed = self.prices.iter().filter(|(c, _)| same(c)).map(|(_, p)| *p);
        same(&self.currency).then_some(own).into_iter().chain(listed).find(|p| p.price > 0.0)
    }

    /// Sets the price in `currency`: the price of the part when it is in that currency, else that
    /// of the list, a new one for one unit; 0 takes the list price away.
    pub fn set_price_in(&mut self, currency: &str, price: f32) {
        let currency = currency.trim();
        if self.currency.trim().eq_ignore_ascii_case(currency) {
            self.price = price;
            return;
        }
        let key = self.prices.keys().find(|c| c.trim().eq_ignore_ascii_case(currency)).cloned().unwrap_or_else(|| currency.to_ascii_uppercase());
        if price > 0.0 {
            self.prices.entry(key).or_default().price = price;
        } else {
            self.prices.remove(&key);
        }
    }

    /// Sets the price in `currency` from the price of a single unit: the price unit stays.
    pub fn set_single_price_in(&mut self, currency: &str, price: f32) {
        self.set_price_in(currency, price);
        let unit = self.price_in(currency).map_or(1, |p| p.price_unit.max(1));
        self.set_price_in(currency, price * unit as f32);
    }

    /// Sets how many units the price in `currency` refers to; false without a price in it.
    pub fn set_price_unit_in(&mut self, currency: &str, unit: u32) -> bool {
        if self.currency.trim().eq_ignore_ascii_case(currency.trim()) {
            self.price_unit = unit;
            return true;
        }
        let list = self.prices.iter_mut().find(|(c, _)| c.trim().eq_ignore_ascii_case(currency.trim()));
        list.map(|(_, p)| p.price_unit = unit).is_some()
    }

    /// The part with its texts in `lang` and its price in `currency` (empty: its own), 0 when it has
    /// none in it; none when that is the part as it is.
    pub fn shown(&self, lang: &str, currency: &str) -> Option<Part> {
        let (description, note) = (self.description_in(lang), self.note_in(lang));
        let currency = currency.trim();
        let price = if currency.is_empty() { None } else { Some(self.price_in(currency).unwrap_or_default()) };
        let same_price = price.is_none_or(|p| (p.price, p.price_unit, currency) == (self.price, self.price_unit, self.currency.as_str()));
        if same_price && description == self.description && note == self.note {
            return None;
        }
        let mut out = Part { description: description.into(), note: note.into(), ..self.clone() };
        if let Some(p) = price {
            (out.price, out.price_unit, out.currency) = (p.price, p.price_unit, currency.into());
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests;
