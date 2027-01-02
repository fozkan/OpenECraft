//! Allocation of numbered values (roadmap 2.31, `docs/architecture/operations.md#allocation`): counters kept
//! in the project per group and scope key, a preview of the next value, reuse of freed values when the
//! counter allows it, and a mark of every value given automatically, which the engine turns into a
//! `TypedOp::Allocate` of the step. The tags of new devices follow the project's tag format
//! ([`DeviceTags`]), an expression of the format language: `letter & pad_digits(page, 2) & "." & column & row` gives `-Q09.2B` to a breaker on page 9, column 2, row B.

use std::collections::BTreeSet;

use crate::geom::P;
use crate::model::Project;

pub use crate::model::allocation::*;

/// How the next tag of a device is found: a tag of its own that clashes get a suffix, or a counter.
enum TagPlan {
    Fixed(String, Counter),
    Counted(Counter),
}

impl Project {
    /// The names a new device tag must not repeat: tags on the pages, cables, harnesses and devices that are not placed.
    pub fn tags_in_use(&self) -> impl Iterator<Item = &str> {
        self.pages
            .iter()
            .flat_map(|pg| pg.symbols.iter().map(|s| s.tag.as_str()))
            .chain(self.cables.iter().map(|c| c.tag.as_str()))
            .chain(self.harnesses.iter().map(|h| h.tag.as_str()))
            .chain(self.unplaced_tags())
    }

    /// How the tag of a device of `letter` in `structure` placed `at` (page index and position) is found by
    /// `format`; by letters and counter when the format needs a place and there is none, or cannot be read.
    fn tag_plan(&self, format: &str, at: Option<(usize, P)>, structure: &str, letter: &str) -> TagPlan {
        let settings = &self.device_tags;
        let plain = || TagFormat::parse(PLAIN).expect("the plain format is valid");
        let format = TagFormat::parse(format).unwrap_or_else(|_| plain());
        let at = at.filter(|(page, _)| *page < self.pages.len());
        let format = if format.by_place() && at.is_none() { plain() } else { format };
        let filled = match at {
            Some((page, pos)) => {
                let frame = crate::frame::of_page(self, page);
                // A rung numbered after the page names the page itself.
                let name = if crate::frame::rung_names_page(self, page, pos) { "" } else { self.pages[page].name.as_str() };
                format.fill(letter, name, &crate::frame::column_of(self, page, pos), &frame.row_of(pos))
            }
            None => format.fill(letter, "", "", ""),
        };
        let counter = |prefix: String, suffix: String, digits: usize, start: u64| {
            let mut c = Counter { group: DEVICE.into(), prefix, suffix, digits, start, step: settings.step.max(1).into(), reuse: settings.reuse, key: None };
            c.key = scope_by_ids(&self.structures, &c.pattern());
            c
        };
        let head = format!("{structure}-{}", filled.head);
        match filled.counter {
            Some((digits, suffix)) => TagPlan::Counted(counter(head, suffix, digits, settings.start.into())),
            None => TagPlan::Fixed(head.clone(), Counter { step: 1, ..counter(format!("{head}."), String::new(), 0, 2) }),
        }
    }

    /// The tag `plan` gives next with the names of `reserved` taken too, and the counter and number it comes from
    /// (none: a tag of its own).
    fn next_of(&self, plan: TagPlan, reserved: &BTreeSet<String>) -> (String, Option<(Counter, u64)>) {
        let names = || self.tags_in_use().chain(reserved.iter().map(String::as_str));
        match plan {
            TagPlan::Fixed(tag, _) if !names().any(|t| t == tag) && !self.numbering.given.iter().any(|g| g.value == tag) => (tag, None),
            TagPlan::Fixed(_, c) | TagPlan::Counted(c) => {
                let n = self.numbering.preview(&c, names());
                (c.value(n), Some((c, n)))
            }
        }
    }

    /// Gives the tag of `plan` with the names of `reserved` taken too and marks it as given automatically.
    fn allocate_by(&mut self, plan: TagPlan, reserved: &BTreeSet<String>) -> String {
        let (tag, counter) = self.next_of(plan, reserved);
        match counter {
            Some((c, n)) => self.numbering.record(DEVICE, &c.scope(), &tag, Some(n + c.step.max(1))),
            None => self.numbering.record(DEVICE, &tag, &tag, None),
        }
        tag
    }

    /// The tag a device of `letter` in `structure` placed `at` (page index and position) gets next by the project's
    /// format ([`DeviceTags`]), with the names of `reserved` taken too; nothing changes.
    pub fn preview_device_tag(&self, at: Option<(usize, P)>, structure: &str, letter: &str, reserved: &BTreeSet<String>) -> String {
        self.next_of(self.tag_plan(self.device_tags.format_of(letter), at, structure, letter), reserved).0
    }

    /// Gives a device of `letter` in `structure` placed `at` its tag ([`Project::preview_device_tag`]), marked as
    /// given automatically.
    pub fn allocate_device_tag(&mut self, at: Option<(usize, P)>, structure: &str, letter: &str) -> String {
        let plan = self.tag_plan(self.device_tags.format_of(letter), at, structure, letter);
        self.allocate_by(plan, &BTreeSet::new())
    }

    /// Next free tag of `letter` in `structure` without a place, e.g. `=A1-K3` (counted per structure, as `=A1-K1` and
    /// `=A2-K1` are different devices), with the names of `reserved` taken too: the letters and the counter, also
    /// for cables, harnesses and terminal strips. Nothing changes.
    pub fn next_tag_reserved(&self, structure: &str, letter: &str, reserved: &BTreeSet<String>) -> String {
        self.next_of(self.tag_plan(PLAIN, None, structure, letter), reserved).0
    }

    /// [`Project::next_tag_reserved`] without reserved names.
    pub fn next_tag(&self, structure: &str, letter: &str) -> String {
        self.next_tag_reserved(structure, letter, &BTreeSet::new())
    }

    /// Gives the tag [`Project::next_tag`] previews, marked as given automatically.
    pub fn allocate_tag(&mut self, structure: &str, letter: &str) -> String {
        self.allocate_tag_reserved(structure, letter, &BTreeSet::new())
    }

    /// Takes back the device tags given since `before` that no object has: a paste may give a tag and then rename the
    /// device. Their numbers are free again.
    pub fn drop_unused_tags(&mut self, before: Numbering) {
        let given = self.numbering.given.split_off(before.given.len().min(self.numbering.given.len()));
        let used: BTreeSet<&str> = self.tags_in_use().collect();
        let kept: Vec<Given> = given.iter().filter(|g| g.group != DEVICE || used.contains(g.value.as_str())).cloned().collect();
        if kept.len() == given.len() {
            self.numbering.given.extend(kept);
            return;
        }
        self.numbering = before;
        for g in kept {
            self.numbering.record(&g.group, &g.scope, &g.value, g.next);
        }
        self.numbering.key_by_ids(&self.structures);
    }

    /// Marks the name of the page at `page` (one just added) as given automatically.
    pub fn page_number_given(&mut self, page: usize) {
        if let Some(pg) = self.pages.get(page) {
            self.numbering.mark_page(pg.id, &pg.name);
        }
    }

    /// Gives the page at `page` the name `name` the program found, marked as given automatically; a page that has it
    /// already stays as it is, without a mark.
    pub fn give_page_number(&mut self, page: usize, name: String) {
        if self.pages[page].name != name {
            self.pages[page].name = name;
            self.page_number_given(page);
        }
    }

    /// Gives the page at `page` the name `name` its user typed: it is not marked, also when this step gave it a number.
    pub fn type_page_name(&mut self, page: usize, name: String) {
        self.numbering.unmark_page(self.pages[page].id);
        self.pages[page].name = name;
    }

    /// Gives the page at `page` the name `name` that keeps its number (it moved to another section): it is marked
    /// when this step gave it the number.
    pub fn follow_page_name(&mut self, page: usize, name: String) {
        let given = self.numbering.unmark_page(self.pages[page].id);
        self.pages[page].name = name;
        if given {
            self.page_number_given(page);
        }
    }

    /// Gives the tag [`Project::next_tag_reserved`] previews, marked as given automatically.
    pub fn allocate_tag_reserved(&mut self, structure: &str, letter: &str, reserved: &BTreeSet<String>) -> String {
        let plan = self.tag_plan(PLAIN, None, structure, letter);
        self.allocate_by(plan, reserved)
    }

    /// Gives a copy of the device `name` (`-2K5`) in `structure` the next free number before the letters (`-3K5`), marked
    /// as given automatically; none for a name without such a number.
    pub fn allocate_prefix_reserved(&mut self, structure: &str, name: &str, reserved: &BTreeSet<String>) -> Option<String> {
        let name = name.strip_prefix('-')?.trim_end_matches('?');
        let suffix = name.trim_start_matches(|c: char| c.is_ascii_digit());
        let digits = name.len() - suffix.len();
        if digits == 0 || !suffix.starts_with(char::is_alphabetic) {
            return None;
        }
        // Leading zeros give the width.
        let digits = if name.starts_with('0') { digits } else { 0 };
        let mut c = Counter { group: DEVICE.into(), prefix: format!("{structure}-"), suffix: suffix.into(), digits, start: 1, step: 1, reuse: self.device_tags.reuse, key: None };
        c.key = scope_by_ids(&self.structures, &c.pattern());
        Some(self.allocate_by(TagPlan::Counted(c), reserved))
    }
}

#[cfg(test)]
mod tests;
