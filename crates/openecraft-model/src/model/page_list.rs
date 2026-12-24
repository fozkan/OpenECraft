//! The pages of a project, each shared and copied on write: a clone of the list (a snapshot, a query
//! input, the committed project of the history) costs one reference count per page, an edit copies the
//! page it changes. Read and written like a `Vec<Page>`, also in the files.

use super::Page;
use serde::{Deserialize, Serialize};
use std::ops::{Index, IndexMut, Range, RangeBounds, RangeFrom, RangeInclusive, RangeTo};
use std::sync::Arc;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PageList(Vec<Arc<Page>>);

pub type Iter<'a> = std::iter::Map<std::slice::Iter<'a, Arc<Page>>, fn(&'a Arc<Page>) -> &'a Page>;
pub type IntoIter = std::iter::Map<std::vec::IntoIter<Arc<Page>>, fn(Arc<Page>) -> Page>;

/// The pages to change. A page another list shares is copied when the iterator hands it out: a walk
/// that changes few of them picks them with [`IterMut::filter`] or [`IterMut::find`] right after
/// [`PageList::iter_mut`], which look at the pages without copying them.
pub struct IterMut<'a>(std::slice::IterMut<'a, Arc<Page>>);

impl PageList {
    pub const fn new() -> PageList {
        PageList(Vec::new())
    }

    /// The shared pages: to hold one without a copy, or to tell by its address that it did not change.
    pub fn as_arcs(&self) -> &[Arc<Page>] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> Iter<'_> {
        self.0.iter().map(|pg| &**pg)
    }

    pub fn iter_mut(&mut self) -> IterMut<'_> {
        IterMut(self.0.iter_mut())
    }

    pub fn get(&self, at: usize) -> Option<&Page> {
        self.0.get(at).map(|pg| &**pg)
    }

    pub fn get_mut(&mut self, at: usize) -> Option<&mut Page> {
        self.0.get_mut(at).map(Arc::make_mut)
    }

    pub fn first(&self) -> Option<&Page> {
        self.get(0)
    }

    pub fn last(&self) -> Option<&Page> {
        self.0.last().map(|pg| &**pg)
    }

    pub fn last_mut(&mut self) -> Option<&mut Page> {
        self.0.last_mut().map(Arc::make_mut)
    }

    pub fn push(&mut self, page: Page) {
        self.0.push(Arc::new(page));
    }

    /// Puts `page` in the place of the first page with its id, if there is one.
    pub fn put(&mut self, page: Arc<Page>) {
        if let Some(slot) = self.0.iter_mut().find(|pg| pg.id == page.id) {
            *slot = page;
        }
    }

    pub fn pop(&mut self) -> Option<Page> {
        self.0.pop().map(Arc::unwrap_or_clone)
    }

    pub fn insert(&mut self, at: usize, page: Page) {
        self.0.insert(at, Arc::new(page));
    }

    pub fn remove(&mut self, at: usize) -> Page {
        Arc::unwrap_or_clone(self.0.remove(at))
    }

    /// Runs `f` on every page, for a walk that changes few of them and knows which only by doing it: a
    /// shared page `f` leaves equal stays shared. `f` must not change only what `==` leaves out (the
    /// device references).
    pub fn update(&mut self, mut f: impl FnMut(&mut Page)) {
        for pg in &mut self.0 {
            if let Some(own) = Arc::get_mut(pg) {
                f(own);
                continue;
            }
            let mut copy = Page::clone(pg);
            f(&mut copy);
            if copy != **pg {
                *pg = Arc::new(copy);
            }
        }
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&Page) -> bool) {
        self.0.retain(|pg| keep(pg));
    }

    pub fn swap(&mut self, a: usize, b: usize) {
        self.0.swap(a, b);
    }

    pub fn reverse(&mut self) {
        self.0.reverse();
    }

    pub fn sort_by_key<K: Ord>(&mut self, mut key: impl FnMut(&Page) -> K) {
        self.0.sort_by_key(|pg| key(pg));
    }

    pub fn sort_by(&mut self, mut order: impl FnMut(&Page, &Page) -> std::cmp::Ordering) {
        self.0.sort_by(|a, b| order(a, b));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn truncate(&mut self, len: usize) {
        self.0.truncate(len);
    }

    pub fn drain(&mut self, range: impl RangeBounds<usize>) -> std::vec::Drain<'_, Arc<Page>> {
        self.0.drain(range)
    }
}

impl<'a> IterMut<'a> {
    /// `Iterator::find` that copies the page found only.
    pub fn find(mut self, mut is: impl FnMut(&&Page) -> bool) -> Option<&'a mut Page> {
        self.0.find(|pg| is(&&***pg)).map(Arc::make_mut)
    }

    /// `Iterator::filter` that copies the pages kept only.
    pub fn filter(self, mut keep: impl FnMut(&&Page) -> bool) -> impl DoubleEndedIterator<Item = &'a mut Page> {
        self.0.filter(move |pg| keep(&&***pg)).map(Arc::make_mut)
    }
}

impl<'a> Iterator for IterMut<'a> {
    type Item = &'a mut Page;

    fn next(&mut self) -> Option<&'a mut Page> {
        self.0.next().map(Arc::make_mut)
    }

    // The pages skipped are not copied.
    fn nth(&mut self, n: usize) -> Option<&'a mut Page> {
        self.0.nth(n).map(Arc::make_mut)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl DoubleEndedIterator for IterMut<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back().map(Arc::make_mut)
    }
}

impl ExactSizeIterator for IterMut<'_> {}

/// Shared pages are equal without being read.
impl PartialEq for PageList {
    fn eq(&self, other: &PageList) -> bool {
        self.0.len() == other.0.len() && self.0.iter().zip(&other.0).all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
    }
}

impl std::fmt::Debug for PageList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl Index<usize> for PageList {
    type Output = Page;

    fn index(&self, at: usize) -> &Page {
        &self.0[at]
    }
}

impl IndexMut<usize> for PageList {
    fn index_mut(&mut self, at: usize) -> &mut Page {
        Arc::make_mut(&mut self.0[at])
    }
}

macro_rules! index_range {
    ($($range:ty),*) => {
        $(impl Index<$range> for PageList {
            type Output = [Arc<Page>];

            fn index(&self, at: $range) -> &[Arc<Page>] {
                &self.0[at]
            }
        })*
    };
}

index_range!(Range<usize>, RangeFrom<usize>, RangeTo<usize>, RangeInclusive<usize>);

impl From<Vec<Page>> for PageList {
    fn from(pages: Vec<Page>) -> PageList {
        pages.into_iter().collect()
    }
}

impl FromIterator<Page> for PageList {
    fn from_iter<I: IntoIterator<Item = Page>>(pages: I) -> PageList {
        PageList(pages.into_iter().map(Arc::new).collect())
    }
}

impl FromIterator<Arc<Page>> for PageList {
    fn from_iter<I: IntoIterator<Item = Arc<Page>>>(pages: I) -> PageList {
        PageList(pages.into_iter().collect())
    }
}

impl Extend<Page> for PageList {
    fn extend<I: IntoIterator<Item = Page>>(&mut self, pages: I) {
        self.0.extend(pages.into_iter().map(Arc::new));
    }
}

impl Extend<Arc<Page>> for PageList {
    fn extend<I: IntoIterator<Item = Arc<Page>>>(&mut self, pages: I) {
        self.0.extend(pages);
    }
}

impl<'a> IntoIterator for &'a PageList {
    type Item = &'a Page;
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut PageList {
    type Item = &'a mut Page;
    type IntoIter = IterMut<'a>;

    fn into_iter(self) -> IterMut<'a> {
        self.iter_mut()
    }
}

impl IntoIterator for PageList {
    type Item = Page;
    type IntoIter = IntoIter;

    fn into_iter(self) -> IntoIter {
        self.0.into_iter().map(Arc::unwrap_or_clone)
    }
}

#[cfg(test)]
mod tests;
