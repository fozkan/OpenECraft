//! What of a project may not be edited, so that an editor shows it before an edit is refused: the answers of the judge that
//! refuses the edits, asked of one state of the project ([`held::read_only`], [`SectionRights::read_only`]).

use super::*;

/// What may not be edited, with the reasons the refusals give. An object it does not know (a new one) may be edited as far
/// as it tells.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadOnly {
    /// Every edit is refused: the filter of a section fails.
    all: Option<String>,
    /// The pages on which nothing may be drawn.
    pages: BTreeMap<u64, String>,
    /// The pages that may not be deleted.
    kept: BTreeSet<u64>,
    /// The symbols whose texts may not change.
    texts: BTreeSet<u64>,
    /// The devices and cables whose data may not change, by tag.
    devices: BTreeMap<String, String>,
    cables: BTreeMap<String, String>,
    /// The devices that may not be renamed.
    names: BTreeSet<String>,
    /// The data of the whole project may not change.
    project: bool,
}

impl ReadOnly {
    /// Adds what `judge`, made of one state of the project as before and after, refuses.
    // shortcut: walks the whole project once per step while a section limits it, as `held::refused` does; follow the pages
    // the step names when that is felt on large projects.
    pub(super) fn add(&mut self, judge: Result<Judge, String>) {
        let judge = match judge {
            Ok(judge) => judge,
            Err(e) => {
                self.all.get_or_insert(e);
                return;
            }
        };
        let drawn: HashSet<&str> = judge.was.symbols.values().filter(|s| !s.is_cable_symbol()).map(|s| s.tag.as_str()).collect();
        for tag in &judge.was.devices {
            if judge.renames(tag, drawn.contains(tag)).is_err() {
                self.names.insert(tag.to_string());
            }
            if let Err(e) = judge.device(&judge.data, tag) {
                self.devices.entry(tag.to_string()).or_insert(e);
            }
        }
        for tag in &judge.was.cables {
            if let Err(e) = judge.cable(&judge.data, tag) {
                self.cables.entry(tag.to_string()).or_insert(e);
            }
        }
        self.project |= judge.project("harnesses").is_err();
        // The answer for the texts of a symbol is that of every symbol of its device on pages alike.
        let mut known: HashMap<(bool, Option<Owner>), bool> = HashMap::new();
        for p in &judge.was.prj.pages {
            let shut = judge.page(&judge.pages, p.id).err();
            for s in &p.symbols {
                let texts = || {
                    let other = SymbolInst { label: format!("{} ", s.label), ..s.clone() };
                    judge.item(p.id, Some(&Object::Symbol(Box::new(s.clone()))), Some(&Object::Symbol(Box::new(other)))).is_err()
                };
                if *known.entry((shut.is_some(), owner_of_symbol(s))).or_insert_with(texts) {
                    self.texts.insert(s.id);
                }
            }
            if judge.whole_page(p).is_err() {
                self.kept.insert(p.id);
            }
            if let Some(e) = shut {
                self.pages.entry(p.id).or_insert(e);
            }
        }
    }

    /// Why nothing may be drawn, moved or deleted on the page `id`.
    pub fn page(&self, id: u64) -> Option<&str> {
        self.all.as_ref().or_else(|| self.pages.get(&id)).map(String::as_str)
    }

    /// Whether the page `id` may not be deleted for what is on it. A delete that takes a device out of the section, as its
    /// main function goes, is refused only when it is made.
    pub fn keeps(&self, id: u64) -> bool {
        self.all.is_some() || self.kept.contains(&id)
    }

    /// Why the texts of the symbol `s` on the page `page` may not change.
    pub fn texts(&self, page: u64, s: &SymbolInst) -> Option<&str> {
        if self.all.is_none() && !self.texts.contains(&s.id) {
            return None;
        }
        self.page(page).or_else(|| self.data_of(s))
    }

    /// Why the data of the device `tag` may not change.
    pub fn device(&self, tag: &str) -> Option<&str> {
        self.all.as_ref().or_else(|| self.devices.get(tag)).map(String::as_str)
    }

    /// Whether the device `tag` may not be renamed: its symbols and its data decide, each by its own right. A rename that
    /// also changes other data naming the device is refused only when it is made.
    pub fn keeps_name(&self, tag: &str) -> bool {
        self.all.is_some() || self.names.contains(tag)
    }

    /// Why the data of the cable `tag` may not change.
    pub fn cable(&self, tag: &str) -> Option<&str> {
        self.all.as_ref().or_else(|| self.cables.get(tag)).map(String::as_str)
    }

    /// Why the data of the device or cable of the symbol `s` may not change.
    pub fn data_of(&self, s: &SymbolInst) -> Option<&str> {
        match owner_of_symbol(s)? {
            Owner::Device(tag) => self.device(&tag),
            Owner::Cable(tag) => self.cable(&tag),
        }
    }

    /// Why nothing of the item `id` of the page `page` may change; none when some edit of it is accepted: on a page that
    /// is read only the texts of a symbol, the data of its device or cable, or the harness of a wire.
    /// The label and the text of a further placement are those of its function, which the caller asks about.
    pub fn item(&self, page: &Page, id: u64) -> Option<&str> {
        let why = self.page(page.id)?;
        let cable = |tag: &str| !tag.is_empty() && self.cable(tag).is_none();
        let open = if let Some(s) = page.symbols.iter().find(|s| s.id == id) {
            self.texts(page.id, s).is_none() || !s.tag.is_empty() && self.data_of(s).is_none()
        } else if let Some(w) = page.wires.iter().find(|w| w.id == id) {
            self.all.is_none() && !self.project || cable(&w.cable)
        } else {
            cables_of(page).any(|(item, tag)| item == id && cable(tag))
        };
        (!open).then_some(why)
    }
}

#[cfg(test)]
mod tests;
