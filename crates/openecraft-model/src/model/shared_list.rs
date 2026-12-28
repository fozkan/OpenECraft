//! A list whose rows are each shared and copied on write, for the pages of a project and the enclosures of
//! its panel layout: a clone of the list (a snapshot, a query input, the committed project of the history)
//! costs one reference count per row, an edit copies the row it changes. Read and written like a `Vec<T>`,
//! also in the files.

use super::{panel::Enclosure, Page};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::{Index, IndexMut, Range, RangeBounds, RangeFrom, RangeInclusive, RangeTo};
use std::sync::Arc;

#[derive(Serialize, Deserialize)]
#[serde(transparent)]
pub struct SharedList<T>(Vec<Arc<T>>);

/// Whether `a` and `b` hold the same, a value that is not a number too (`==` never finds such a value equal to itself):
/// those that are not equal to themselves are compared by their text, which costs nothing for the others. As in `==` the
/// ids a text is bound to (`DeviceRef`, `CableRef`) are left out, and 0.0 is -0.0. So a `Debug` written by hand for data of a
/// page may leave nothing else out: two different values would count as the same.
#[allow(clippy::eq_op)]
pub(crate) fn same<T: PartialEq + std::fmt::Debug + ?Sized>(a: &T, b: &T) -> bool {
    a == b || (a != a && b != b && compared(&format!("{a:?}")) == compared(&format!("{b:?}")))
}

/// The debug text `text` without what `==` leaves out; what stands in quotes, the texts of the user, stays as it is.
fn compared(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let reference = ["DeviceRef(", "CableRef("].into_iter().find(|name| rest.starts_with(name));
        let taken = if c == '"' {
            // Up to the closing quote, over the escaped ones.
            let mut escaped = false;
            rest[1..].find(|c| c == '"' && !escaped || { escaped = c == '\\' && !escaped; false }).map_or(rest.len(), |end| end + 2)
        } else if rest.starts_with("'\"'") {
            3
        } else if let Some(name) = reference {
            out.push_str(name);
            rest = rest[name.len()..].trim_start_matches(|c: char| c.is_ascii_digit());
            continue;
        } else if rest.strip_prefix("-0.0").is_some_and(|after| !after.starts_with(|c: char| c.is_ascii_digit())) {
            rest = &rest[1..];
            continue;
        } else {
            c.len_utf8()
        };
        out.push_str(&rest[..taken]);
        rest = &rest[taken..];
    }
    out
}

/// The pages of a project.
pub type PageList = SharedList<Page>;

/// The enclosures of a panel layout.
pub type EnclosureList = SharedList<Enclosure>;

impl<T> Clone for SharedList<T> {
    fn clone(&self) -> Self {
        SharedList(self.0.clone())
    }
}

impl<T> Default for SharedList<T> {
    fn default() -> Self {
        SharedList::new()
    }
}

pub type Iter<'a, T> = std::iter::Map<std::slice::Iter<'a, Arc<T>>, fn(&'a Arc<T>) -> &'a T>;
pub type IntoIter<T> = std::iter::Map<std::vec::IntoIter<Arc<T>>, fn(Arc<T>) -> T>;

/// The rows to change. A row another list shares is copied when the iterator hands it out: a walk
/// that changes few of them picks them with [`IterMut::filter`] or [`IterMut::find`] right after
/// [`SharedList::iter_mut`], which look at the rows without copying them.
pub struct IterMut<'a, T>(std::slice::IterMut<'a, Arc<T>>);

impl<T> SharedList<T> {
    pub const fn new() -> SharedList<T> {
        SharedList(Vec::new())
    }

    /// The shared rows: to hold one without a copy, or to tell by its address that it did not change.
    pub fn as_arcs(&self) -> &[Arc<T>] {
        &self.0
    }

    /// The shared rows, to put, move or take out whole ones.
    pub fn as_arcs_mut(&mut self) -> &mut Vec<Arc<T>> {
        &mut self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> Iter<'_, T> {
        self.0.iter().map(|row| &**row)
    }

    pub fn iter_mut(&mut self) -> IterMut<'_, T>
    where
        T: Clone,
    {
        IterMut(self.0.iter_mut())
    }

    pub fn get(&self, at: usize) -> Option<&T> {
        self.0.get(at).map(|row| &**row)
    }

    pub fn get_mut(&mut self, at: usize) -> Option<&mut T>
    where
        T: Clone,
    {
        self.0.get_mut(at).map(Arc::make_mut)
    }

    pub fn first(&self) -> Option<&T> {
        self.get(0)
    }

    pub fn last(&self) -> Option<&T> {
        self.0.last().map(|row| &**row)
    }

    pub fn first_mut(&mut self) -> Option<&mut T>
    where
        T: Clone,
    {
        self.get_mut(0)
    }

    pub fn last_mut(&mut self) -> Option<&mut T>
    where
        T: Clone,
    {
        self.0.last_mut().map(Arc::make_mut)
    }

    pub fn push(&mut self, row: T) {
        self.0.push(Arc::new(row));
    }

    pub fn pop(&mut self) -> Option<T>
    where
        T: Clone,
    {
        self.0.pop().map(Arc::unwrap_or_clone)
    }

    pub fn insert(&mut self, at: usize, row: T) {
        self.0.insert(at, Arc::new(row));
    }

    pub fn remove(&mut self, at: usize) -> T
    where
        T: Clone,
    {
        Arc::unwrap_or_clone(self.0.remove(at))
    }

    /// Runs `f` on every row, for a walk that changes few of them and knows which only by doing it: a
    /// shared row `f` leaves equal stays shared. `f` must not change only what `==` leaves out (the
    /// device references).
    pub fn update(&mut self, mut f: impl FnMut(&mut T))
    where
        T: Clone + PartialEq,
    {
        for row in &mut self.0 {
            if let Some(own) = Arc::get_mut(row) {
                f(own);
                continue;
            }
            let mut copy = T::clone(row);
            f(&mut copy);
            if copy != **row {
                *row = Arc::new(copy);
            }
        }
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        self.0.retain(|row| keep(row));
    }

    pub fn swap(&mut self, a: usize, b: usize) {
        self.0.swap(a, b);
    }

    pub fn reverse(&mut self) {
        self.0.reverse();
    }

    pub fn sort_by_key<K: Ord>(&mut self, mut key: impl FnMut(&T) -> K) {
        self.0.sort_by_key(|row| key(row));
    }

    pub fn sort_by(&mut self, mut order: impl FnMut(&T, &T) -> std::cmp::Ordering) {
        self.0.sort_by(|a, b| order(a, b));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn truncate(&mut self, len: usize) {
        self.0.truncate(len);
    }

    pub fn drain(&mut self, range: impl RangeBounds<usize>) -> std::vec::Drain<'_, Arc<T>> {
        self.0.drain(range)
    }
}

impl PageList {
    /// Puts `page` in the place of the first page with its id, if there is one.
    pub fn put(&mut self, page: Arc<Page>) {
        if let Some(slot) = self.0.iter_mut().find(|row| row.id == page.id) {
            *slot = page;
        }
    }

    /// Shares the pages of `other`, with what their holders are bound to: the pages `ids`, known to be equal to those here in
    /// the same places, and others that are held apart but equal. Pages shared already cost nothing.
    pub(crate) fn share(&mut self, other: &PageList, ids: &[u64]) {
        for (mine, theirs) in self.0.iter_mut().zip(&other.0).filter(|(mine, theirs)| !Arc::ptr_eq(mine, theirs)) {
            if mine.id == theirs.id && (ids.contains(&mine.id) || mine == theirs) {
                *mine = theirs.clone();
            }
        }
    }

    /// Shares the pages with `other` that can stand for each other ([`Page::interchangeable`]), of those
    /// here that `of` names by id: a step leaves the pages it did not change shared, so that the next one
    /// tells by their address that they did not change. A page both share is not looked at. Gives how many
    /// were. Unlike [`PageList::share`] it takes no page as known to be equal and leaves apart what is bound otherwise.
    pub fn share_same(&mut self, other: &PageList, of: impl Fn(u64) -> bool) -> usize {
        let mut read = 0;
        let mut by_id: Option<HashMap<u64, &Arc<Page>>> = None;
        for (i, own) in self.0.iter_mut().enumerate() {
            let at = other.0.get(i);
            if at.is_some_and(|pg| Arc::ptr_eq(own, pg)) || !of(own.id) {
                continue;
            }
            // The list may have other pages before this one.
            let found = at.filter(|pg| pg.id == own.id).or_else(|| by_id.get_or_insert_with(|| other.0.iter().map(|pg| (pg.id, pg)).collect()).get(&own.id).copied());
            if let Some(pg) = found.filter(|pg| !Arc::ptr_eq(own, pg)) {
                read += 1;
                if own.interchangeable(pg) {
                    *own = pg.clone();
                }
            }
        }
        read
    }
}

impl<'a, T: Clone> IterMut<'a, T> {
    /// `Iterator::find` that copies the row found only.
    pub fn find(mut self, mut is: impl FnMut(&&T) -> bool) -> Option<&'a mut T> {
        self.0.find(|row| is(&&***row)).map(Arc::make_mut)
    }

    /// `Iterator::filter` that copies the rows kept only.
    pub fn filter(self, mut keep: impl FnMut(&&T) -> bool) -> impl DoubleEndedIterator<Item = &'a mut T> {
        self.0.filter(move |row| keep(&&***row)).map(Arc::make_mut)
    }
}

impl<'a, T: Clone> Iterator for IterMut<'a, T> {
    type Item = &'a mut T;

    fn next(&mut self) -> Option<&'a mut T> {
        self.0.next().map(Arc::make_mut)
    }

    // The rows skipped are not copied.
    fn nth(&mut self, n: usize) -> Option<&'a mut T> {
        self.0.nth(n).map(Arc::make_mut)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl<T: Clone> DoubleEndedIterator for IterMut<'_, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back().map(Arc::make_mut)
    }
}

impl<T: Clone> ExactSizeIterator for IterMut<'_, T> {}

/// Shared rows are equal without being read.
impl<T: PartialEq> PartialEq for SharedList<T> {
    fn eq(&self, other: &SharedList<T>) -> bool {
        self.0.len() == other.0.len() && self.0.iter().zip(&other.0).all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for SharedList<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl<T> Index<usize> for SharedList<T> {
    type Output = T;

    fn index(&self, at: usize) -> &T {
        &self.0[at]
    }
}

impl<T: Clone> IndexMut<usize> for SharedList<T> {
    fn index_mut(&mut self, at: usize) -> &mut T {
        Arc::make_mut(&mut self.0[at])
    }
}

macro_rules! index_range {
    ($($range:ty),*) => {
        $(impl<T> Index<$range> for SharedList<T> {
            type Output = [Arc<T>];

            fn index(&self, at: $range) -> &[Arc<T>] {
                &self.0[at]
            }
        })*
    };
}

index_range!(Range<usize>, RangeFrom<usize>, RangeTo<usize>, RangeInclusive<usize>);

impl<T> From<Vec<T>> for SharedList<T> {
    fn from(rows: Vec<T>) -> SharedList<T> {
        rows.into_iter().collect()
    }
}

impl<T> FromIterator<T> for SharedList<T> {
    fn from_iter<I: IntoIterator<Item = T>>(rows: I) -> SharedList<T> {
        SharedList(rows.into_iter().map(Arc::new).collect())
    }
}

impl<T> FromIterator<Arc<T>> for SharedList<T> {
    fn from_iter<I: IntoIterator<Item = Arc<T>>>(rows: I) -> SharedList<T> {
        SharedList(rows.into_iter().collect())
    }
}

impl<T> Extend<T> for SharedList<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, rows: I) {
        self.0.extend(rows.into_iter().map(Arc::new));
    }
}

impl<T> Extend<Arc<T>> for SharedList<T> {
    fn extend<I: IntoIterator<Item = Arc<T>>>(&mut self, rows: I) {
        self.0.extend(rows);
    }
}

impl<'a, T> IntoIterator for &'a SharedList<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut SharedList<T> {
    type Item = &'a mut T;
    type IntoIter = IterMut<'a, T>;

    fn into_iter(self) -> IterMut<'a, T> {
        self.iter_mut()
    }
}

impl<T: Clone> IntoIterator for SharedList<T> {
    type Item = T;
    type IntoIter = IntoIter<T>;

    fn into_iter(self) -> IntoIter<T> {
        self.0.into_iter().map(Arc::unwrap_or_clone)
    }
}

#[cfg(test)]
mod tests;
