//! Local changes of a shared project that the editor replaced with the server's
//! version (a save left them out, another user changed them first, a lock was refused
//! or lost). A copy of the local project is kept, so that the changes can be compared,
//! exported or taken over again on purpose; nothing of them is lost silently.

use super::{changes, merge, page, rows_by_page, Owned, Target};
use crate::model::Project;
use serde::{Deserialize, Serialize};

/// Copies kept at most (the oldest are dropped).
pub const MAX_KEPT: usize = 20;

/// Why local changes were replaced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeptReason {
    /// A save left them out: locked or changed by another user, or not allowed.
    #[default]
    NotSaved,
    /// Another user changed them before this session got the lock.
    Changed,
    /// The lock was refused or could not be requested.
    Refused,
    /// The session no longer holds the lock when the server's version arrived.
    NoLock,
}

/// The kept copies as an application stores them between sessions.
pub fn kept_to_json(kept: &[Kept]) -> String {
    serde_json::to_string(kept).unwrap_or_default()
}

/// The copies of [`kept_to_json`]; none for something else.
pub fn kept_from_json(text: &str) -> Option<Vec<Kept>> {
    serde_json::from_str(text).ok()
}

/// Local version of `targets` of a shared project, replaced by the server's version
/// of `revision`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// Address of the project server.
    pub server: String,
    /// Name of the project on the server.
    pub name: String,
    pub user: String,
    pub revision: u64,
    pub reason: KeptReason,
    pub targets: Vec<Target>,
    /// When it happened (shown as is).
    pub time: String,
    /// The local project before the replacement.
    pub project: Project,
}

impl Kept {
    /// The copy of the local changes (`before`, edited from the server's `base`) that
    /// `after` replaced; none if no local change was lost. A changed page that `after`
    /// no longer has (another user removed it) is lost too.
    pub fn capture(base: &Project, before: &Project, after: &Project, reason: KeptReason) -> Option<Kept> {
        let differ = changes(after, before);
        let removed = |t: &Target| matches!(t, Target::Page(id) if page(after, *id).is_none());
        let targets: Vec<Target> = changes(base, before).into_iter().filter(|t| differ.contains(t) || removed(t)).collect();
        (!targets.is_empty()).then(|| Kept { reason, targets, project: before.clone(), ..Default::default() })
    }

    /// Belongs to the project `name` of the server `server`.
    pub fn of(&self, server: &str, name: &str) -> bool {
        self.server.trim_end_matches('/') == server.trim_end_matches('/') && super::name_key(&self.name) == super::name_key(name)
    }

    /// Targets whose kept version differs from `current` (the others need nothing); a kept
    /// page that `current` no longer has (another user removed it) differs too.
    pub fn differing(&self, current: &Project) -> Vec<Target> {
        let differ = changes(current, &self.project);
        self.targets.iter().copied().filter(|t| differ.contains(t) || self.removed(current, *t)).collect()
    }

    /// `target` is a page of the kept version that `current` does not have.
    pub fn removed(&self, current: &Project, target: Target) -> bool {
        matches!(target, Target::Page(id) if page(current, id).is_none() && page(&self.project, id).is_some())
    }
}

/// Adds `kept` to `list` (newest last): a copy equal to the newest one of its project
/// is not added twice; at most [`MAX_KEPT`] stay. Returns whether `list` changed.
pub fn keep(list: &mut Vec<Kept>, kept: Kept) -> bool {
    let newest = list.iter().rev().find(|k| k.of(&kept.server, &kept.name));
    if newest.is_some_and(|k| k.targets == kept.targets && k.project == kept.project) {
        return false;
    }
    list.push(kept);
    if list.len() > MAX_KEPT {
        let drop = list.len() - MAX_KEPT;
        list.drain(..drop);
    }
    true
}

/// `current` with the kept version of `targets` taken over, as a change of the user:
/// it needs the locks like any other edit. Pages that only `current` has stay (pages of
/// others added meanwhile), the review and the newest object id are those of `current`.
/// A kept page that `current` no longer has comes back behind the page before it in
/// `kept` (a change of the page list, which needs the lock of the project data too).
pub fn restore(current: &Project, kept: &Project, targets: &[Target]) -> Project {
    let mut owned = Owned::default();
    for t in targets {
        owned.add(*t);
    }
    let mut out = merge(current, kept, &owned);
    if owned.project {
        for p in &current.pages {
            if page(&out, p.id).is_none() {
                out.pages.push(p.clone());
            }
        }
    }
    let mut rows = None;
    for (i, p) in kept.pages.iter().enumerate() {
        if !targets.contains(&Target::Page(p.id)) || page(&out, p.id).is_some() {
            continue;
        }
        let at = kept.pages[..i].iter().rev().find_map(|b| out.pages.iter().position(|o| o.id == b.id)).map_or(0, |j| j + 1);
        out.pages.insert(at, p.clone());
        if let Some(r) = rows.get_or_insert_with(|| rows_by_page(kept)).remove(&p.id) {
            out.property_rows.absorb(r);
        }
    }
    out.review = current.review.clone();
    out.inspection = current.inspection.clone();
    out.next_id = current.next_id.max(kept.next_id);
    // A page that came back follows the options as they are now.
    crate::options::settle(&mut out);
    out
}

#[cfg(test)]
mod tests;
