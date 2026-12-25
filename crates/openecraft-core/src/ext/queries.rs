//! Checks as queries of the engine (`openecraft-query`, roadmap 2.4, B6 and E3). A check that
//! declares its reads ([`Reads::Declared`]) is the query `check`: its inputs are the areas of
//! the project and the analysis it declared (the same [`Areas`] the reports read), the part of
//! the project it compares by value ([`Slice`]), its function and the language. An edit that
//! leaves them equal recomputes nothing; one that changes them recomputes that check only. A
//! check that reads [`Reads::Everything`] is not asked here: the host runs it after every change.
//! Each check has a database of its own, so the checks run at the same time where the platform
//! has threads.

use super::{Check, Declared, Reads, Slice};
use crate::analysis::Analysis;
use crate::issue::{Issue, Severity};
use crate::model::Project;
use crate::report_queries::{take_undeclared, Area, Areas, Reader, Undeclared};
use openecraft_query::{Db, Durability, Error, Query};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// The reads of a check as an input: equal for the same functions.
struct FnIn(Declared);

impl PartialEq for FnIn {
    fn eq(&self, other: &Self) -> bool {
        let slice = match (&self.0.slice, &other.0.slice) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        Arc::ptr_eq(&self.0.run, &other.0.run) && slice && self.0.areas == other.0.areas
    }
}

type Context = (*const Project, *const Analysis);

thread_local! {
    /// The project and analysis of the check being computed (a query is a plain function of the
    /// database, so they are handed over here).
    static CONTEXT: Cell<Option<Context>> = const { Cell::new(None) };
}

const CHECK: Query<(), Result<Vec<Issue>, String>> = Query { name: "check", run: check_query };

fn check_query(db: &Db, _: ()) -> Result<Result<Vec<Issue>, String>, Error> {
    // Issues with a finished text are made in the language of the run.
    db.input::<_, String>("lang", &())?;
    let f = db.input::<_, FnIn>("check_fn", &())?;
    let d = &f.0;
    let slice = match d.slice {
        Some(_) => Some(db.input::<_, Slice>("check_slice", &())?),
        None => None,
    };
    if d.areas.is_empty() && slice.is_none() {
        // Declares reads but no areas: nothing is synced for it, so every run is a change.
        db.input::<_, u64>("analysis", &())?;
    }
    let (prj, an) = CONTEXT.with(Cell::get).expect("a check query runs inside CheckQueries::issues");
    // SAFETY: `CheckQueries::ask` sets the context from references that outlive the call and clears it before returning.
    let (prj, an) = unsafe { (&*prj, &*an) };
    let found = (d.run)(&Reader::recording(prj, an, db, &d.areas, slice.as_deref()));
    // Ended before it was done: nothing to keep.
    if super::cancel::seen() {
        return Err(Error::Cancelled);
    }
    Ok(found)
}

/// The issues of the checks that declare their reads, kept from run to run. A clone goes on
/// with the results of the original.
#[derive(Default)]
pub struct CheckQueries {
    areas: Areas,
    /// The runs so far: the input `analysis`, which a check reads when it declared no areas or read an area
    /// it did not declare ([`Reader`]), so that it runs again every time.
    runs: u64,
    dbs: BTreeMap<String, Mutex<Db>>,
    /// Areas checks read without declaring them, each once, for tests.
    undeclared: Mutex<Undeclared<Area>>,
}

impl Clone for CheckQueries {
    fn clone(&self) -> Self {
        let dbs = self.dbs.iter().filter_map(|(name, db)| Some((name.clone(), Mutex::new(db.lock().ok()?.clone())))).collect();
        let undeclared = Mutex::new(self.undeclared.lock().map(|u| u.clone()).unwrap_or_default());
        CheckQueries { areas: self.areas.clone(), runs: self.runs, dbs, undeclared }
    }
}

impl CheckQueries {
    /// Brings what `checks` read up to date with `prj` and `an`; then [`CheckQueries::ask`]
    /// gives their issues, from several threads at once if the host likes.
    pub fn prepare<'a>(&mut self, checks: impl IntoIterator<Item = &'a Check>, prj: &Project, an: &Analysis) {
        self.runs += 1;
        let mut areas: Vec<Area> = Vec::new();
        for c in checks {
            let Reads::Declared(d) = &c.reads else { continue };
            for a in &d.areas {
                if !areas.contains(a) {
                    areas.push(*a);
                }
            }
            self.dbs.entry(c.name.clone()).or_default();
        }
        self.areas.sync(prj, an, &areas);
    }

    /// The issues `check` finds in `prj` and `an`, without its name set, after
    /// [`CheckQueries::prepare`] for it; `None` for a check that reads everything (or when the
    /// run was cancelled): the caller runs it.
    pub fn ask(&self, check: &Check, prj: &Project, an: &Analysis) -> Option<Vec<Issue>> {
        let Reads::Declared(d) = &check.reads else { return None };
        let mut db = self.dbs.get(&check.name)?.lock().ok()?;
        db.set_input("lang", &(), openecraft_i18n::lang().code().to_string(), Durability::High);
        db.set_input("check_fn", &(), FnIn(d.clone()), Durability::High);
        db.set_input("analysis", &(), self.runs, Durability::Low);
        if let Some(slice) = &d.slice {
            db.set_input("check_slice", &(), slice(prj), Durability::Low);
        }
        self.areas.set(&mut db, &d.areas);
        CONTEXT.with(|c| c.set(Some((prj, an))));
        let found = db.get(&CHECK, ());
        CONTEXT.with(|c| c.set(None));
        let undeclared = take_undeclared();
        if !undeclared.is_empty() {
            if let Ok(mut u) = self.undeclared.lock() {
                undeclared.into_iter().for_each(|a| u.record(&check.name, a));
            }
        }
        Some(match (*found.ok()?).clone() {
            Ok(issues) => issues,
            Err(e) => vec![crate::issue!(Severity::Error, None, "Check {} failed: {}", check.name, e)],
        })
    }

    /// [`CheckQueries::prepare`] and [`CheckQueries::ask`] for one check.
    pub fn issues(&mut self, check: &Check, prj: &Project, an: &Analysis) -> Option<Vec<Issue>> {
        self.prepare([check], prj, an);
        self.ask(check, prj, an)
    }

    /// How often declared checks ran their function (not counting results kept).
    pub fn recomputed(&self) -> usize {
        self.dbs.values().filter_map(|db| db.lock().ok().map(|db| db.recomputed(CHECK.name))).sum()
    }

    /// The checks that read an area of the project or the analysis they did not declare, with the
    /// area, each once (for tests: every entry is a bug of the check, the list must be empty).
    pub fn undeclared(&self) -> Vec<(String, Area)> {
        self.undeclared.lock().map(|u| u.list()).unwrap_or_default()
    }
}
