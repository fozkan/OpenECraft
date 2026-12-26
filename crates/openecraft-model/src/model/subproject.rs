//! Data of `crate::subproject` that the project file holds (see `docs/architecture.md`).

use super::Project;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The command that takes what the project changed since into a branch: it brings the project as it is.
pub const BRANCH_UPDATE: &str = "branch_update";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Subprojects {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<Parent>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Child>,
    /// The working sections that branches hold ([`Project::held_sections`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<HeldSection>,
    /// In the project of a branch: the working section it is limited to ([`Project::branch_limit`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<HeldSection>,
    /// In the project of a branch: which of its starts it goes on from, a new one after each [`BRANCH_UPDATE`]. A state
    /// of the history names its start this way, so that the undo of an update goes back to the start before.
    #[serde(skip_serializing_if = "is_first")]
    pub start: u32,
}

/// A working section handed to a branch (roadmap 2.39): the project keeps its objects as they are until the branch is
/// merged or the section released.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct HeldSection {
    pub branch: String,
    pub section: String,
    /// The ID of the project it was handed out from: a copy, which has another, neither holds nor is limited.
    pub project: String,
    /// The ids of the pages, devices and cables the section held when the branch was made.
    pub objects: BTreeSet<u64>,
    /// The ids of what the section selects of the project, but the branch does not hold: the project added it to the
    /// section since the branch was made.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub outside: BTreeSet<u64>,
}

/// The project a subproject was taken from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Parent {
    /// Name of the main project.
    pub project: String,
    /// Name of the subproject in the main project.
    pub name: String,
    pub pages: Vec<u64>,
    pub exported: String,
}

/// A subproject taken out of this project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Child {
    pub name: String,
    pub description: String,
    /// Ids of the pages taken out.
    pub pages: Vec<u64>,
    pub exported: String,
    /// Date of the last insertion; empty: not inserted yet.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub inserted: String,
    /// Being edited in the subproject: its pages are locked here.
    pub out: bool,
    /// Pages that were locked before the subproject was taken out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub locked_before: Vec<u64>,
    /// First id reserved for the subproject when it was taken out (0: files of older
    /// versions); a subproject file of an earlier extraction counts below it.
    #[serde(skip_serializing_if = "is_zero")]
    pub first_id: u64,
}

/// Ids reserved for the new objects of one subproject.
pub const ID_RANGE: u64 = 1 << 20;

impl Subprojects {
    /// The counter of client 0 after the ids reserved for the subprojects taken out
    /// (0: none reserved).
    pub fn reserved_end(&self) -> u64 {
        self.children.iter().filter(|c| c.first_id > 0).map(|c| c.first_id + ID_RANGE).max().unwrap_or(0)
    }
}

fn is_first(v: &u32) -> bool {
    *v == 0
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

impl Subprojects {
    pub fn is_empty(&self) -> bool {
        self.parent.is_none() && self.children.is_empty() && self.held.is_empty() && self.limit.is_none() && self.start == 0
    }

    pub fn child(&self, name: &str) -> Option<&Child> {
        self.children.iter().find(|c| c.name == name)
    }
}

impl Project {
    /// The working sections that branches of this project hold.
    pub fn held_sections(&self) -> impl Iterator<Item = &HeldSection> {
        self.subprojects.held.iter().filter(|h| h.project == self.info.id)
    }

    /// The working section this project, that of a branch, is limited to.
    pub fn branch_limit(&self) -> Option<&HeldSection> {
        self.subprojects.limit.as_ref().filter(|h| h.project == self.info.id)
    }
}
