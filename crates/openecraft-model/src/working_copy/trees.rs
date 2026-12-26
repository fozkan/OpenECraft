//! A client number for each linked work tree of a git repository (roadmap 3.29). The work trees of a repository lie on one
//! computer and are edited at the same time, so they cannot share its number as reclones do: both would go on from one
//! counter. The computer gives each linked work tree a slot of the project, and the project with the slot
//! ([`Installed::tree_key`]) takes the place of the project everywhere in the record: it has counters, numbers given up and
//! an ID in the client table of its own. The main work tree keeps the number of the computer. The slot of a work tree that is
//! gone goes to the next new one with all of that, as there are only [`super::MAX_NUMBER`] numbers.

use super::{choose_without, Computer, Installed};
use crate::objectid::Clients;
use std::collections::BTreeSet;

/// Between the project and the slot in the key of a linked work tree: in no project ID.
const SLOT: char = '\n';

/// The project of a key of the record ([`Installed::tree_key`]).
pub(super) fn project_in(key: &str) -> &str {
    key.split(SLOT).next().unwrap_or(key)
}

/// A slot taken since the record was last written.
#[derive(Clone, Debug, PartialEq)]
pub struct Claim {
    project: String,
    slot: String,
    /// The work tree that had it.
    was: Option<String>,
    tree: String,
}

impl Computer {
    /// Takes the slots of `other`, the record on disk, and those claimed here that no other program took meanwhile.
    pub(super) fn merge_trees(&mut self, other: &Computer) {
        self.trees = other.trees.clone();
        for claim in &self.claims {
            let slots = self.trees.entry(claim.project.clone()).or_default();
            if slots.get(&claim.slot) == claim.was.as_ref() {
                slots.insert(claim.slot.clone(), claim.tree.clone());
            }
        }
    }

    /// The numbers the other work trees of the project of `key` count under, that of the main one also before it wrote any.
    pub(super) fn beside(&self, key: &str, clients: &Clients) -> BTreeSet<u16> {
        let project = project_in(key);
        let mut taken: BTreeSet<u16> = self.counters.iter().filter(|(other, _)| *other != key && project_in(other) == project).flat_map(|(_, counters)| counters.keys().copied()).collect();
        if key != project {
            let retired = self.retired.get(project).cloned().unwrap_or_default();
            taken.extend(choose_without(clients, &self.id_in(project), &retired, self.seed(project)));
        }
        taken
    }

    /// A number the linked work tree of `key` counted under before and nobody has in `clients`.
    pub(super) fn counted(&self, key: &str, clients: &Clients) -> Option<u16> {
        let known = self.counters.get(key).filter(|_| key != project_in(key))?;
        known.keys().copied().find(|number| clients.get(*number).is_none() && !self.is_retired(key, *number))
    }
}

impl Installed {
    /// What the record keys the project `project` by in the linked work tree whose git folder is `tree`. `gone`: whether
    /// the git folder of another one was removed. A record of this run alone knows no work trees.
    pub fn tree_key(&mut self, project: &str, tree: &str, gone: impl Fn(&str) -> bool) -> String {
        if self.store.is_none() || project.is_empty() {
            return project.to_string();
        }
        self.reread();
        let key = |slot: &str| format!("{project}{SLOT}{slot}");
        let slot_of = |c: &Computer| c.trees.get(project).and_then(|slots| slots.iter().find(|(_, at)| *at == tree)).map(|(slot, _)| slot.clone());
        if let Some(slot) = slot_of(&self.computer) {
            return key(&slot);
        }
        let free = self.computer.trees.get(project).and_then(|slots| slots.iter().find(|(_, at)| gone(at))).map(|(slot, at)| (slot.clone(), at.clone()));
        if let Some((slot, at)) = free {
            if self.claim(project, &slot, Some(at.clone()), tree).is_ok() {
                // Another program can have been faster.
                self.reread();
                if slot_of(&self.computer).as_ref() == Some(&slot) {
                    return key(&slot);
                }
            } else {
                self.computer.claims.pop();
                self.computer.trees.entry(project.into()).or_default().insert(slot, at);
            }
        }
        let slot = format!("{:016x}", super::random());
        // Nobody else has this one: when it cannot be written now, it goes with the next counter.
        let _ = self.claim(project, &slot, None, tree);
        key(&slot)
    }

    fn claim(&mut self, project: &str, slot: &str, was: Option<String>, tree: &str) -> Result<(), String> {
        self.computer.trees.entry(project.into()).or_default().insert(slot.into(), tree.into());
        self.computer.claims.push(Claim { project: project.into(), slot: slot.into(), was, tree: tree.into() });
        self.write()
    }

    /// Notes the number `client` of the linked work tree of `key` at once: another one that is opened before this one
    /// writes an object takes another.
    pub(super) fn reserve(&mut self, key: &str, client: u16) {
        if client == 0 || key == project_in(key) || self.computer.counters.get(key).is_some_and(|counters| counters.contains_key(&client)) {
            return;
        }
        self.computer.counters.entry(key.into()).or_default().insert(client, 0);
        // Written with the next counter otherwise, which no file goes before.
        let _ = self.write();
    }
}

#[cfg(test)]
mod tests;
