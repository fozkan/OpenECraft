//! Local copy of the server's parts, catalogs and users and what is being edited.
//! No UI code, so the editing rules (new parts, renames, unsaved changes, catalogs,
//! users) are unit testable.

use openecraft_parts::api::{ServerInfo, UserUpdate};
use openecraft_parts::portal::{catalog_id, Catalog, HistoryEntry, PartsRight, Role, User};
use openecraft_parts::areas::{paste, Area};
use openecraft_parts::{natural_cmp, unique_number, variant, Manufacturers, Part, PartsDb};
use openecraft_edz::EdzFile;
use openecraft_ui::client::Reply;
use std::collections::BTreeSet;

/// The part in the editor.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    /// Part number on the server; `None` for a part that was never saved.
    pub original: Option<String>,
    pub part: Part,
}

/// Request the application has to send after a server reply.
#[derive(Clone, Debug, PartialEq)]
pub enum FollowUp {
    /// Load all parts again.
    Reload,
    /// Remove the old number of a renamed part.
    Delete(String),
    /// Load all parts again and store these files with their parts (pictures and
    /// macros of an imported EDZ file).
    Attach(Vec<EdzFile>),
    /// Upload the next batch of the parts of an imported file.
    Upload(Vec<Part>),
}

/// A catalog being edited; `original` is its id on the server (`None`: new).
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogDraft {
    pub original: Option<String>,
    pub catalog: Catalog,
}

/// A user being edited. An empty password keeps the current one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserDraft {
    pub new: bool,
    pub name: String,
    pub update: UserUpdate,
    /// Directory of the user; empty for a local account.
    pub provider: String,
    /// Local groups, separated by commas (a directory sets the groups of its users).
    pub groups: String,
}

impl UserDraft {
    /// The request to save the user.
    pub fn request(&self) -> UserUpdate {
        let groups = self.groups.split(',').map(str::trim).filter(|g| !g.is_empty()).map(String::from).collect();
        let local = self.provider.is_empty();
        UserUpdate { groups: local.then_some(groups), password: if local { self.update.password.clone() } else { String::new() }, ..self.update.clone() }
    }
}

#[derive(Default)]
pub struct Session {
    /// Parts on the server (as of the last download).
    pub parts: Vec<Part>,
    pub revision: u64,
    pub loaded: bool,
    pub draft: Option<Draft>,
    pub catalogs: Vec<Catalog>,
    pub catalog: Option<CatalogDraft>,
    pub users: Vec<User>,
    pub user: Option<UserDraft>,
    /// The manufacturers of the server, and as they are being edited.
    pub makers: Manufacturers,
    pub makers_draft: Manufacturers,
    /// The server keeps a list of the manufacturers: not one of an older version.
    pub makers_kept: bool,
    /// Changes of the open part (loaded on request).
    pub history: Option<(String, Vec<HistoryEntry>)>,
    /// Files of an EDZ file being uploaded, stored with their parts once the parts are.
    pub pending_files: Vec<EdzFile>,
    /// Further batches of the parts of a file being uploaded
    /// ([`openecraft_parts::api::import_batches`]), sent one after the other.
    pub pending_parts: Vec<Vec<Part>>,
    /// Files of the last imported file left out: larger than the server takes.
    pub skipped_files: Vec<String>,
    /// The parts checked in the tree.
    pub checked: BTreeSet<String>,
    /// The part to open once the parts being uploaded are loaded again.
    pub open_next: Option<String>,
}

impl Session {
    pub fn get(&self, number: &str) -> Option<&Part> {
        self.parts.iter().find(|p| p.number == number)
    }

    /// Server version of the draft.
    fn saved(&self) -> Option<&Part> {
        self.draft.as_ref()?.original.as_deref().and_then(|n| self.get(n))
    }

    /// True if the draft has changes that are not on the server.
    pub fn dirty(&self) -> bool {
        match &self.draft {
            None => false,
            Some(d) => self.saved() != Some(&d.part),
        }
    }

    /// The draft's part number belongs to another part on the server.
    pub fn number_taken(&self) -> bool {
        // Like the server: numbers that differ only in case are the same.
        let key = |n: &str| n.to_lowercase();
        self.draft.as_ref().is_some_and(|d| {
            d.original.as_deref() != Some(d.part.number.as_str()) && self.parts.iter().any(|p| key(&p.number) == key(&d.part.number))
        })
    }

    /// Part-number consistency of the draft. A server of one's own only warns: the part
    /// can still be saved. A server of the shared parts refuses the same findings.
    pub fn consistency_findings(&self) -> Vec<openecraft_parts::quality::Finding> {
        self.draft.as_ref().map(|d| openecraft_parts::quality::consistency(&d.part, false, &self.makers)).unwrap_or_default()
    }

    /// Why the draft cannot be saved, if it cannot.
    pub fn save_problem(&self) -> Option<&'static str> {
        let d = self.draft.as_ref()?;
        if d.part.number.trim().is_empty() {
            Some("The part number must not be empty")
        } else if !openecraft_parts::quality::number_problems(&d.part.number).is_empty() {
            Some("The part number is not allowed")
        } else if self.number_taken() {
            Some("Part number already exists")
        } else if d.part.links.iter().any(|l| !l.is_web() || !l.archive_is_web()) {
            Some(openecraft_i18n::tr_const!("Every link needs a web address (http, https)"))
        } else {
            None
        }
    }

    pub fn selected(&self) -> Option<&str> {
        self.draft.as_ref().map(|d| d.original.as_deref().unwrap_or(&d.part.number))
    }

    /// True if the caller (`info`: the server's answer for the token) may change the
    /// part in the editor: a saved part of a manufacturer they may edit, or a new part
    /// when they may edit any. Otherwise the editor only shows it.
    pub fn may_change(&self, info: Option<&ServerInfo>) -> bool {
        let (Some(info), Some(d)) = (info, self.draft.as_ref()) else { return false };
        match &d.original {
            Some(n) => info.may_edit(self.get(n).map_or(d.part.manufacturer.as_str(), |p| p.manufacturer.as_str())),
            None => info.can_edit(),
        }
    }

    /// Opens a server part in the editor.
    pub fn select(&mut self, number: &str) {
        self.draft = self.get(number).map(|p| Draft { original: Some(p.number.clone()), part: p.clone() });
    }

    /// Discards the changes of the draft.
    pub fn revert(&mut self) {
        match self.draft.as_ref().and_then(|d| d.original.clone()) {
            Some(n) => self.select(&n),
            None => self.draft = None,
        }
    }

    /// Starts a new part.
    pub fn new_part(&mut self) {
        let number = unique_number(&self.parts, "NEW.PART");
        self.draft = Some(Draft { original: None, part: Part { number, manufacturer: "NEW".into(), ..Default::default() } });
    }

    /// Starts a new shared accessory list (roadmap F13.4).
    pub fn new_accessory_list(&mut self) {
        self.draft = Some(Draft { original: None, part: openecraft_ui::part_editor::new_accessory_list(openecraft_core::parts::new_list_key()) });
    }

    /// Starts a new part as a copy of the draft.
    pub fn copy_part(&mut self) {
        if let Some(d) = &self.draft {
            let to = self.copy_number(&d.part.number);
            let copy = variant::copies(&d.part.number, &to, &[], &|_| Some(d.part.clone()), &|n| self.has_number(n));
            self.draft = copy.and_then(|parts| parts.into_iter().next()).map(|part| Draft { original: None, part });
        }
    }

    /// Whether the server has a part `number`; like there, numbers that differ only in case are the same.
    pub fn has_number(&self, number: &str) -> bool {
        self.parts.iter().any(|p| p.number.to_lowercase() == number.to_lowercase())
    }

    /// The number a copy of part `number` is offered.
    pub fn copy_number(&self, number: &str) -> String {
        match self.draft.as_ref().is_some_and(|d| d.part.number == number && d.part.is_accessory_list()) {
            true => openecraft_core::parts::new_list_key(),
            false => unique_number(&self.parts, &format!("{number}_COPY")),
        }
    }

    /// The open part as the server has it, for what is done with its data: not a new one and none with changes.
    pub fn copy_source(&self) -> Option<&String> {
        self.saved().filter(|_| !self.dirty()).map(|p| &p.number)
    }

    /// The variants of part `number`.
    pub fn variants<'a>(&'a self, number: &'a str) -> impl Iterator<Item = &'a Part> {
        self.parts.iter().filter(move |p| p.variant_of == number)
    }

    /// Part `number` as new parts: the copy `to` and copies of the chosen `variants`.
    pub fn copied(&self, number: &str, to: &str, variants: &BTreeSet<String>) -> Option<Vec<Part>> {
        let along: Vec<String> = self.variants(number).map(|p| p.number.clone()).filter(|n| variants.contains(n)).collect();
        variant::copies(number, to, &along, &|n| self.get(n).cloned(), &|n| self.has_number(n))
    }

    /// The checked parts the data of the open part can be put on, and how many more the caller (`info`) may not change.
    /// None where no data can be taken: no part is open, it has changes, or it is an accessory list.
    pub fn paste_targets(&self, info: Option<&ServerInfo>) -> (Vec<&Part>, usize) {
        let Some(from) = self.copy_source().filter(|n| self.get(n).is_some_and(|p| !p.is_accessory_list())) else { return (Vec::new(), 0) };
        let checked = self.checked.iter().filter(|n| *n != from).filter_map(|n| self.get(n)).filter(|p| !p.is_accessory_list());
        let (may, held): (Vec<&Part>, Vec<&Part>) = checked.partition(|p| info.is_some_and(|i| i.may_on_part(PartsRight::EditParts, p)));
        (may, held.len())
    }

    /// The checked parts with the `areas` of the open part, without those that had the same data already.
    pub fn pasted(&self, info: Option<&ServerInfo>, areas: &BTreeSet<Area>) -> Vec<Part> {
        let Some(from) = self.copy_source().and_then(|n| self.whole(n)) else { return Vec::new() };
        let areas: Vec<Area> = areas.iter().copied().collect();
        let (targets, _) = self.paste_targets(info);
        targets.into_iter().cloned().filter_map(|mut p| (!paste(&from, &mut p, &areas).is_empty()).then_some(p)).collect()
    }

    /// The first `most` checked parts.
    pub fn compared(&self, most: usize) -> Vec<Part> {
        self.checked.iter().take(most).filter_map(|n| self.whole(n)).collect()
    }

    /// Part `number` with the fields of its bases.
    fn whole(&self, number: &str) -> Option<Part> {
        self.get(number).map(|p| variant::resolve(p, &|n| self.get(n)).into_owned())
    }

    /// Puts `parts` up for an upload in batches, after which `open` is opened, and gives the first batch.
    pub fn start_upload(&mut self, parts: Vec<Part>, open: Option<String>) -> Vec<Part> {
        let mut batches = openecraft_parts::api::import_batches(parts).into_iter();
        let first = batches.next().unwrap_or_default();
        self.pending_parts = batches.rev().collect();
        self.open_next = open;
        first
    }

    /// All parts as a parts database (export).
    pub fn database(&self) -> PartsDb {
        let mut db = PartsDb::new(self.parts.clone());
        db.manufacturers = self.makers.clone();
        db
    }

    /// True if the list of the manufacturers has changes that are not on the server.
    pub fn makers_dirty(&self) -> bool {
        self.makers_draft != self.makers
    }

    /// True if the caller may change the list of the manufacturers of the server.
    pub fn may_change_makers(&self, info: Option<&ServerInfo>) -> bool {
        self.makers_kept && info.is_some_and(ServerInfo::may_edit_manufacturers)
    }

    /// Opens a server catalog, or starts a new one (`None`) for `manufacturer`.
    pub fn select_catalog(&mut self, id: Option<&str>, manufacturer: &str) {
        self.catalog = match id {
            Some(id) => self.catalogs.iter().find(|c| c.id == id).map(|c| CatalogDraft { original: Some(c.id.clone()), catalog: c.clone() }),
            None => Some(CatalogDraft { original: None, catalog: Catalog { manufacturer: manufacturer.into(), ..Default::default() } }),
        };
    }

    /// The catalog whose logo may be changed now: a stored catalog without unsaved
    /// changes (a changed logo replaces the open catalog with the server's).
    pub fn logo_target(&self) -> Option<&str> {
        let d = self.catalog.as_ref()?;
        let id = d.original.as_deref()?;
        self.catalogs.iter().any(|c| c.id == id && *c == d.catalog).then_some(id)
    }

    /// The catalog to save, with an id derived from the name for new catalogs; or
    /// why it cannot be saved.
    pub fn catalog_to_save(&self) -> Result<Catalog, &'static str> {
        let d = self.catalog.as_ref().ok_or("No catalog open")?;
        let mut c = d.catalog.clone();
        if c.id.trim().is_empty() {
            c.id = catalog_id(&c.name);
        }
        if c.id.is_empty() {
            return Err("The catalog needs a name");
        }
        if d.original.as_deref() != Some(c.id.as_str()) && self.catalogs.iter().any(|x| x.id.eq_ignore_ascii_case(&c.id)) {
            return Err("A catalog with this id exists already");
        }
        c.links.retain(|l| !l.url.trim().is_empty());
        if c.links.iter().any(|l| !l.is_web() || !l.archive_is_web()) {
            return Err(openecraft_i18n::tr_const!("Every link needs a web address (http, https)"));
        }
        Ok(c)
    }

    pub fn select_user(&mut self, name: Option<&str>) {
        self.user = match name {
            Some(n) => self.users.iter().find(|u| u.name == n).map(|u| UserDraft {
                new: false,
                name: u.name.clone(),
                update: UserUpdate { role: u.role, manufacturer: u.manufacturer.clone(), password: String::new(), groups: None },
                provider: u.provider.clone(),
                groups: u.groups.join(", "),
            }),
            None => Some(UserDraft { new: true, ..Default::default() }),
        };
    }

    /// Why the user cannot be saved, if it cannot.
    pub fn user_problem(&self) -> Option<&'static str> {
        let d = self.user.as_ref()?;
        if d.name.trim().is_empty() || d.name.chars().any(char::is_whitespace) {
            Some("The user name must not be empty or contain blanks")
        } else if d.new && self.users.iter().any(|u| u.name.eq_ignore_ascii_case(d.name.trim())) {
            Some("A user with this name exists already")
        } else if d.new && d.update.password.is_empty() {
            Some("A new user needs a password")
        } else if d.update.role == Role::Manufacturer && d.update.manufacturer.trim().is_empty() {
            Some("A manufacturer user needs a manufacturer")
        } else {
            None
        }
    }

    /// Updates the local copy with a server reply.
    /// The parts of an EDZ file, an EPLAN parts XML or a ZIP archive to upload, merged
    /// into the parts of the server and of the shipped catalogs they are
    /// ([`openecraft_parts::merge`]): the first batch, the others and its files wait
    /// for its upload.
    pub fn import_package(&mut self, path: &str, bytes: &[u8]) -> Result<Vec<Part>, String> {
        let edz = if openecraft_edz::package::is_zip(bytes) {
            openecraft_edz::zipped::read(bytes, Some(openecraft_step::parse_step_without), &[], &self.makers)?
        } else {
            openecraft_edz::folder::read_with_library(std::path::Path::new(path), bytes, &[], &self.makers)?
        };
        let shipped: Vec<Part> = openecraft_parts::bundled::all().unwrap_or_default().into_iter().flat_map(|b| b.parts).collect();
        let merged = openecraft_parts::merge::merge_imported_with(edz.parts, self.parts.iter().chain(&shipped), &self.makers);
        let (files, skipped): (Vec<EdzFile>, Vec<EdzFile>) = edz.files.into_iter().map(|mut f| {
            f.part = merged.number_of(&f.part).to_string();
            f
        }).partition(|f| f.data.len() <= openecraft_parts::api::MAX_BODY);
        self.pending_files = files;
        self.skipped_files = skipped.into_iter().map(|f| f.name).collect();
        // Variants after the parts they belong to: the server lets a stored variant follow a part that comes in a later batch.
        let mut parts = merged.parts;
        parts.sort_by_key(Part::is_variant);
        Ok(self.start_upload(parts, None))
    }

    pub fn apply(&mut self, reply: &Reply) -> Option<FollowUp> {
        match reply {
            Reply::Info(Ok(info)) if !self.loaded || info.revision != self.revision => Some(FollowUp::Reload),
            Reply::Parts(Ok(list)) => {
                let keep = self.dirty();
                self.parts = list.parts.clone();
                self.parts.sort_by(|a, b| natural_cmp(&a.number, &b.number));
                self.revision = list.revision;
                self.loaded = true;
                let parts = &self.parts;
                self.checked.retain(|n| parts.iter().any(|p| p.number == *n));
                let next = self.open_next.take();
                if !keep {
                    if let Some(n) = next.filter(|n| self.get(n).is_some()) {
                        self.select(&n);
                    }
                    // Show the current server state of the selected part.
                    match self.draft.as_ref().and_then(|d| d.original.clone()) {
                        Some(n) => self.select(&n),
                        None => self.draft = None,
                    }
                }
                None
            }
            Reply::Saved(Ok(part)) => {
                match self.parts.iter_mut().find(|p| p.number == part.number) {
                    Some(p) => *p = (**part).clone(),
                    None => {
                        self.parts.push((**part).clone());
                        self.parts.sort_by(|a, b| natural_cmp(&a.number, &b.number));
                    }
                }
                let mut follow = None;
                if let Some(d) = self.draft.as_mut().filter(|d| d.part.number == part.number) {
                    if let Some(old) = d.original.replace(part.number.clone()).filter(|old| *old != part.number) {
                        follow = Some(FollowUp::Delete(old));
                    }
                    d.part = (**part).clone();
                }
                follow
            }
            Reply::Deleted(number, Ok(())) => {
                self.parts.retain(|p| &p.number != number);
                self.checked.remove(number);
                if self.draft.as_ref().is_some_and(|d| d.original.as_ref() == Some(number)) {
                    self.draft = None;
                }
                None
            }
            Reply::Imported(Ok(_)) if !self.pending_parts.is_empty() => self.pending_parts.pop().map(FollowUp::Upload),
            Reply::Imported(Ok(_)) if !self.pending_files.is_empty() => Some(FollowUp::Attach(std::mem::take(&mut self.pending_files))),
            Reply::Imported(Ok(_)) => Some(FollowUp::Reload),
            Reply::Imported(Err(_)) => {
                self.pending_files.clear();
                self.pending_parts.clear();
                self.open_next = None;
                None
            }
            Reply::History(number, Ok(h)) => {
                self.history = Some((number.clone(), h.clone()));
                None
            }
            Reply::Catalogs(Ok(list)) => {
                self.catalogs = list.clone();
                if let Some(original) = self.catalog.as_ref().and_then(|d| d.original.clone()) {
                    let changed = self.catalog.as_ref().is_some_and(|d| self.catalogs.iter().find(|c| c.id == original) != Some(&d.catalog));
                    if !changed {
                        self.select_catalog(Some(&original), "");
                    }
                }
                None
            }
            Reply::CatalogSaved(Ok(c)) => {
                self.catalogs.retain(|x| !x.id.eq_ignore_ascii_case(&c.id));
                self.catalogs.push(c.clone());
                self.catalogs.sort_by_key(|c| c.name.to_lowercase());
                self.catalog = Some(CatalogDraft { original: Some(c.id.clone()), catalog: c.clone() });
                None
            }
            Reply::CatalogDeleted(id, Ok(())) => {
                self.catalogs.retain(|c| &c.id != id);
                if self.catalog.as_ref().is_some_and(|d| d.original.as_ref() == Some(id)) {
                    self.catalog = None;
                }
                None
            }
            Reply::Manufacturers(Ok(list)) => {
                // Unsaved changes stay, on top of what others changed meanwhile.
                let mut draft = list.clone().unwrap_or_default();
                draft.take_changes(&self.makers, &self.makers_draft);
                self.makers = list.clone().unwrap_or_default();
                self.makers_draft = draft;
                self.makers_kept = list.is_some();
                None
            }
            Reply::ManufacturersSaved(Ok(list)) => {
                self.makers = list.clone();
                self.makers_draft = list.clone();
                None
            }
            Reply::Users(Ok(list)) => {
                self.users = list.clone();
                None
            }
            Reply::UserSaved(Ok(u)) => {
                self.users.retain(|x| x.name != u.name);
                self.users.push(u.clone());
                self.users.sort_by_key(|u| u.name.to_lowercase());
                self.select_user(Some(&u.name));
                None
            }
            Reply::UserDeleted(name, Ok(())) => {
                self.users.retain(|u| &u.name != name);
                if self.user.as_ref().is_some_and(|d| &d.name == name) {
                    self.user = None;
                }
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
