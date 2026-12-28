//! Verification of an incoming project (queries.md, "Comparison"): one read-only run of the
//! comparison with a reference, the data check and the checks, of which only the findings the
//! reference does not have count as new, and the planning rules.

use openecraft_core::compare::changes::{changes, ObjectChange};
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::Project;
use openecraft_core::rules::{self, CheckResult, Level};
use openecraft_core::verify::Verification;
use std::collections::BTreeSet;

/// The report of a verification.
#[derive(Clone, Debug)]
pub struct Incoming {
    /// What changed from the reference to the incoming project.
    pub changes: Vec<ObjectChange>,
    /// The data check of the incoming project, with the counts of all its check findings.
    pub data: Verification,
    /// Findings of the checks the reference does not have (by finding key).
    pub new_findings: Vec<Issue>,
    /// The rules of the planning rule sets that the incoming project violates.
    pub rules: Vec<CheckResult>,
}

impl Incoming {
    /// No error in the data, among the new findings and among the violated rules.
    pub fn passed(&self) -> bool {
        self.data.count(Severity::Error) == 0
            && !self.new_findings.iter().any(|i| i.severity == Severity::Error)
            && !self.rules.iter().any(|r| r.check.level == Level::Error)
    }
}

/// Verifies `incoming` against `reference` with the built-in checks; changes neither.
pub fn verify_incoming(incoming: &Project, reference: &Project) -> Incoming {
    verify_incoming_with(incoming, reference, changes(reference, incoming))
}

/// [`verify_incoming`] with the changes from the reference found another way (a comparison scheme).
pub fn verify_incoming_with(incoming: &Project, reference: &Project, changes: Vec<ObjectChange>) -> Incoming {
    verify_incoming_by_steps(incoming, Some(reference), changes, &|| true).expect("never ended")
}

/// [`verify_incoming_with`] for a job: `go_on` is asked between the steps, and `false` ends the verification without a
/// report. Without a reference every finding of the checks counts as new.
pub fn verify_incoming_by_steps(incoming: &Project, reference: Option<&Project>, changes: Vec<ObjectChange>, go_on: &dyn Fn() -> bool) -> Option<Incoming> {
    let step = || go_on().then_some(());
    step()?;
    let an = crate::checked_analysis(incoming);
    step()?;
    let known: BTreeSet<String> = reference.map(|r| crate::checked_analysis(r).issues.iter().map(Issue::finding_key).collect()).unwrap_or_default();
    step()?;
    let new_findings = an.issues.iter().filter(|i| !known.contains(&i.finding_key())).cloned().collect();
    let rules = rules::verify(incoming, &an.connections).into_iter().filter(|r| !r.failed.is_empty()).collect();
    step()?;
    Some(Incoming { changes, data: openecraft_core::verify::verify_with(incoming, &an), new_findings, rules })
}

/// Whether the ids of `a` and `b` can be compared: one project, or a page or device of both has the same one. A finding
/// is recognised by the ids of its objects, so between other projects every one would be new.
pub fn share_ids(a: &Project, b: &Project) -> bool {
    let ids = |prj: &Project| -> BTreeSet<u64> { prj.pages.iter().map(|p| p.id).chain(prj.names.iter().map(|(_, id)| *id)).collect() };
    !a.info.id.is_empty() && a.info.id == b.info.id || !ids(a).is_disjoint(&ids(b))
}

#[cfg(test)]
mod tests;
