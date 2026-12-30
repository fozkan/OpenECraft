//! What a copy of a database shares with the original until one of them writes: maps and lists in parts, each
//! behind an `Arc`. A copy costs the same however much they hold, and a write copies the part it falls in.

use crate::key::Key;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

/// The hash of a [`Key`], which is one already: only spread over all bits.
#[derive(Default, Clone, Copy)]
pub(crate) struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(u64::from(*b));
        }
    }
    fn write_u64(&mut self, n: u64) {
        let n = (self.0 ^ n ^ (n >> 32)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = n ^ (n >> 32);
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

pub(crate) type ByKey = BuildHasherDefault<KeyHasher>;
type Part<V> = Arc<HashMap<Key, V, ByKey>>;

/// The parts of a [`Parts`].
pub(crate) const PARTS: usize = 64;
/// The places of a block of [`Blocks`].
pub(crate) const BLOCK: usize = 32;

/// A map by key in [`PARTS`] parts.
#[derive(Clone)]
pub(crate) struct Parts<V> {
    /// None before the first entry.
    parts: Arc<Vec<Part<V>>>,
    len: usize,
}

impl<V> Default for Parts<V> {
    fn default() -> Self {
        Parts { parts: Arc::default(), len: 0 }
    }
}

fn part_of(key: Key) -> usize {
    (key.0 >> 32) as usize % PARTS
}

impl<V: Clone> Parts<V> {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn get(&self, key: Key) -> Option<&V> {
        self.parts.get(part_of(key))?.get(&key)
    }

    pub fn insert(&mut self, key: Key, value: V) {
        let parts = Arc::make_mut(&mut self.parts);
        if parts.is_empty() {
            parts.resize(PARTS, Part::default());
        }
        if Arc::make_mut(&mut parts[part_of(key)]).insert(key, value).is_none() {
            self.len += 1;
        }
    }

    pub fn remove(&mut self, key: Key) -> Option<V> {
        // An absent key copies nothing.
        self.get(key)?;
        let gone = Arc::make_mut(&mut Arc::make_mut(&mut self.parts)[part_of(key)]).remove(&key);
        self.len -= 1;
        gone
    }

    pub fn iter(&self) -> impl Iterator<Item = (Key, &V)> {
        self.parts.iter().flat_map(|part| part.iter()).map(|(key, value)| (*key, value))
    }

    /// How many parts are not those of `other`, for tests.
    #[cfg(test)]
    pub fn apart(&self, other: &Self) -> usize {
        (0..PARTS).filter(|i| !matches!((self.parts.get(*i), other.parts.get(*i)), (Some(a), Some(b)) if Arc::ptr_eq(a, b))).count()
    }
}

type Block<T> = Arc<Vec<Option<Arc<T>>>>;

/// Values at places that stay theirs until they are removed, in blocks of [`BLOCK`].
pub(crate) struct Blocks<T> {
    blocks: Arc<Vec<Block<T>>>,
    /// The places of removed values, taken again first.
    free: Vec<usize>,
    /// The places given out so far.
    places: usize,
}

impl<T> Default for Blocks<T> {
    fn default() -> Self {
        Blocks { blocks: Arc::default(), free: Vec::new(), places: 0 }
    }
}

impl<T> Clone for Blocks<T> {
    fn clone(&self) -> Self {
        Blocks { blocks: self.blocks.clone(), free: self.free.clone(), places: self.places }
    }
}

impl<T> Blocks<T> {
    pub fn get(&self, at: usize) -> Option<&Arc<T>> {
        self.blocks.get(at / BLOCK)?.get(at % BLOCK)?.as_ref()
    }

    fn put(&mut self, at: usize, value: Option<Arc<T>>) {
        Arc::make_mut(&mut Arc::make_mut(&mut self.blocks)[at / BLOCK])[at % BLOCK] = value;
    }

    /// Replaces the value at a place in use.
    pub fn set(&mut self, at: usize, value: T) {
        self.put(at, Some(Arc::new(value)));
    }

    /// The place given to a new value.
    pub fn add(&mut self, value: T) -> usize {
        let at = self.free.pop().unwrap_or_else(|| {
            self.places += 1;
            self.places - 1
        });
        if at / BLOCK == self.blocks.len() {
            Arc::make_mut(&mut self.blocks).push(Arc::new(vec![None; BLOCK]));
        }
        self.set(at, value);
        at
    }

    pub fn remove(&mut self, at: usize) {
        self.put(at, None);
        self.free.push(at);
    }

    /// The blocks, and how many of them are not those of `other`, for tests.
    #[cfg(test)]
    pub fn apart(&self, other: &Self) -> (usize, usize) {
        let apart = self.blocks.iter().enumerate().filter(|(i, block)| !other.blocks.get(*i).is_some_and(|b| Arc::ptr_eq(b, block)));
        (self.blocks.len(), apart.count())
    }
}

#[cfg(test)]
mod tests;
