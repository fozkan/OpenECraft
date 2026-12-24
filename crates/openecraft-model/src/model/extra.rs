//! Fields of a stored object this version does not know (written by a newer
//! version or by a plugin). They are read with the object and written back as
//! they were, so opening and saving a file never loses them. An object holds them
//! as `#[serde(flatten)] extra`: empty (one pointer) in almost every object.
//! The split files write a whole number without `.0` (`storage::canonical`), here too: a
//! value `2.0` comes back as `2`, which every reader of a number takes.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

/// The unknown fields of an object by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extra(Option<Box<Map<String, Value>>>);

impl Extra {
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    /// The unknown fields.
    pub fn fields(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.0.iter().flat_map(|m| m.iter())
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.as_ref()?.get(name)
    }

    /// Removes the field `name` and gives its value.
    pub fn take(&mut self, name: &str) -> Option<Value> {
        let map = self.0.as_mut()?;
        let value = map.remove(name);
        if map.is_empty() {
            self.0 = None;
        }
        value
    }

    /// Takes the fields of `other` this object lacks.
    pub fn fill(&mut self, other: Extra) {
        let Some(other) = other.0 else { return };
        let own = self.0.get_or_insert_with(Default::default);
        for (name, value) in *other {
            own.entry(name).or_insert(value);
        }
    }
}

impl Serialize for Extra {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match &self.0 {
            Some(map) => map.serialize(s),
            None => Map::new().serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for Extra {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Extra, D::Error> {
        let map = Map::<String, Value>::deserialize(d)?;
        Ok(Extra((!map.is_empty()).then(|| Box::new(map))))
    }
}

#[cfg(test)]
mod tests;
