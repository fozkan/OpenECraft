//! Undo over the saves of others (roadmap 2.40, #1131): the project server tells with its state who saved
//! what ([`Saved`]), so that a client refuses the undo of a step another user changed since and names them.

use std::collections::BTreeSet;

use openecraft_core::collab::{changes, Saved, Shared, Snapshot, Target};
use openecraft_core::engine::journal::{utc_time, Line};
use openecraft_core::engine::{diff, property_rows, replay, ClientId, Object, Op, Origin, Txn, TypedOp, Who, PROJECT, UNKNOWN};
use openecraft_core::model::Project;

/// The saves of others a newer server state brings a client.
pub struct OthersSaves {
    /// The server's project before and after them.
    before: Project,
    after: Project,
    saves: Vec<Saved>,
    /// Whether the server told of every save between.
    all: bool,
    /// The user of this client.
    me: String,
}

impl OthersSaves {
    /// What `snapshot` brings `shared`; `own`: it answers a save of `shared`.
    pub fn of(shared: &Shared, snapshot: &Snapshot, own: bool) -> OthersSaves {
        let mut after = snapshot.project.clone();
        after.normalize();
        let mut saves: Vec<Saved> = snapshot.saves.iter().filter(|s| s.revision > shared.revision && s.revision <= snapshot.revision).cloned().collect();
        let all = saves.len() as u64 == snapshot.revision.saturating_sub(shared.revision);
        saves.retain(|s| !(own && s.revision == snapshot.revision && s.user == shared.session.user));
        OthersSaves { before: shared.base.clone(), after, saves, all, me: shared.session.user.clone() }
    }

    /// Who made `op`, a change of the project of this client by the newer state: the users who saved its target since;
    /// one without a name when the server did not tell. None when no save of others changed that value (an edit of this
    /// client the server did not take).
    pub fn who(&self, op: &TypedOp) -> Option<(ClientId, Who)> {
        let targets = match property_rows(op) {
            Some((before, after)) => Some(self.targets_of_rows(&before.changed_objects(after))),
            None if replay::differs(op, &self.before, &self.after) => self.target(op).map(|t| BTreeSet::from([t])),
            None => return None,
        };
        if targets.as_ref().is_some_and(BTreeSet::is_empty) {
            return None;
        }
        let mut saves: Vec<&Saved> = self.saves.iter().filter(|s| targets.as_ref().is_none_or(|t| s.targets.iter().any(|s| t.contains(s)))).collect();
        // A save of the same user is one of this client whose answer was lost, unless nobody else saved the target.
        if saves.iter().any(|s| s.user != self.me) {
            saves.retain(|s| s.user != self.me);
        }
        let Some(last) = saves.last().filter(|_| self.all) else { return (!self.all).then(|| (UNKNOWN, Who::default())) };
        let mut users: Vec<&str> = Vec::new();
        for s in &saves {
            if !s.user.is_empty() && !users.contains(&s.user.as_str()) {
                users.push(&s.user);
            }
        }
        Some((UNKNOWN, Who { author: users.join(" / "), time: utc_time(last.at * 1000) }))
    }

    /// What the values of properties of `objects` that the saves changed belong to.
    fn targets_of_rows(&self, objects: &BTreeSet<u64>) -> BTreeSet<Target> {
        let [before, after] = [&self.before, &self.after].map(|p| p.property_rows.extract(|o| objects.contains(&o)));
        if before == after {
            return BTreeSet::new();
        }
        // By the pages of both states: an object may be on a page of one only.
        let on = |p: &Project| changes(&Project { property_rows: before.clone(), ..p.clone() }, &Project { property_rows: after.clone(), ..p.clone() });
        &on(&self.before) | &on(&self.after)
    }

    /// What a save that made `op` changed; none when the saves do not tell (fields that need no lock).
    fn target(&self, op: &TypedOp) -> Option<Target> {
        let on = |page: u64| if page == PROJECT { Target::Project } else { Target::Page(page) };
        Some(match op {
            TypedOp::Create { object: Object::Page(_), .. } | TypedOp::Delete { object: Object::Page(_), .. } => Target::Project,
            TypedOp::Create { at, .. } | TypedOp::Delete { at, .. } => on(at.parent),
            TypedOp::SetProp { object, page: PROJECT, .. } | TypedOp::Update { object, page: PROJECT, .. } if self.after.pages.iter().any(|p| p.id == *object) => Target::Page(*object),
            TypedOp::SetProp { page, .. } | TypedOp::Update { page, .. } => on(*page),
            TypedOp::Reorder { parent, .. } => on(*parent),
            TypedOp::Move { .. } => return None,
            TypedOp::SetField { after, .. } => match after.name() {
                "review" | "inspection" | "names" | "numbering" | "library_ids" | "next_id" | "client" | "format" => return None,
                _ => Target::Project,
            },
            _ => Target::Project,
        })
    }
}

/// How the states before and after the undo steps take what `sync` makes of `prj` ([`Shared::update`],
/// [`Shared::reopen`]): only the values it changes, so that the steps of this client on pages it no longer has locked
/// stay. What is merged without a lock (review, inspection, counters) is merged with every state; so is all of it where
/// ops do not express the change.
pub fn over_steps(prj: &Project, sync: impl Fn(&Project) -> Project) -> impl Fn(&Project) -> Project {
    let after = sync(prj);
    let line = Line::at(0, 0, "", &Txn::new(ClientId(0), Origin::Editor, "sync", 0, diff(prj, &after).into_iter().map(Op::Typed).collect()), 0);
    let over = move |p: &Project, merged: &Project| {
        let mut p = p.clone();
        replay::replay_theirs(&mut p, &line, &mut replay::Report::default());
        p.review = merged.review.clone();
        p.inspection = merged.inspection.clone();
        p.numbering = merged.numbering.clone();
        p.next_id = merged.next_id;
        p
    };
    let by_ops = over(prj, &after) == after;
    move |p: &Project| {
        let merged = sync(p);
        if by_ops {
            over(p, &merged)
        } else {
            merged
        }
    }
}

#[cfg(test)]
mod tests;
