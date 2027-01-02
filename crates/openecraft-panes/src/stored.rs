//! The settings the editor keeps between sessions in the storage of eframe, as JSON
//! (`openecraft_ui::io::stored`: the desktop also reads what was stored before as
//! RON).

use openecraft_core::macros::MacroLibrary;
use serde::{de::DeserializeOwned, Serialize};

pub use openecraft_remote::stored::app_store;


pub fn get<T: DeserializeOwned>(storage: &dyn eframe::Storage, key: &str) -> Option<T> {
    storage.get_string(key).and_then(|text| openecraft_ui::io::stored(&text))
}

/// [`get`] of a big type with the reader of its library (`openecraft_ui::io::stored_as`).
pub fn get_as<T: DeserializeOwned>(storage: &dyn eframe::Storage, key: &str, json: impl FnOnce(&str) -> Option<T>) -> Option<T> {
    storage.get_string(key).and_then(|text| openecraft_ui::io::stored_as(&text, json))
}

pub fn set<T: Serialize>(storage: &mut dyn eframe::Storage, key: &str, value: &T) {
    if let Ok(text) = serde_json::to_string(value) {
        storage.set_string(key, text);
    }
}

/// The macro library: its macros of several pages are stored apart ([`MacroLibrary::split_pages`]).
pub fn macros(storage: &dyn eframe::Storage) -> Option<MacroLibrary> {
    let read = |key| get_as(storage, key, |text| MacroLibrary::from_json(text).ok());
    let lib = read("macros");
    let Some(pages) = read("macro_pages") else { return lib };
    let mut lib = lib.unwrap_or_default();
    lib.merge(pages);
    Some(lib)
}

/// Stores the library [`macros`] reads.
pub fn set_macros(storage: &mut dyn eframe::Storage, lib: &MacroLibrary) {
    let (macros, pages) = lib.split_pages();
    storage.set_string("macros", macros.to_json());
    storage.set_string("macro_pages", pages.to_json());
}

#[cfg(test)]
mod tests;
