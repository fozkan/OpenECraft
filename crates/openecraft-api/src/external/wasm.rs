//! WASM plugins (roadmap 2.13): a module in the plugin folder (`"wasm"` of `plugin.json`) that answers the requests of
//! the external plugins in the sandbox of `openecraft-wasm`. It has no files, no network and no clock; what it may do with
//! the project it declares as `capabilities`, and its checks, reports and report steps say what they read, so that their
//! results are kept while that stays.

use super::{decode, project_areas, Description, EventDesc, Transport, REMOVAL_TIMEOUT};
use crate::{coded, Check, Effect, ErrorKind, Reads, Registry, Report};
use openecraft_core::ext::cancel;
use openecraft_core::report_queries::Reader;
use openecraft_core::uuid::now_ms;
use openecraft_i18n::tr_fmt;
use openecraft_wasm::{Error, Limits, Sandbox};
use serde_json::Value;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::Duration;

/// What a module may do, by its name in `plugin.json`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Capability {
    /// Requests carry the project, or the parts of it an entry reads.
    ReadProject,
    /// Its commands and its answers to events may change the project.
    EditProject,
}

impl Capability {
    const ALL: [Capability; 2] = [Capability::ReadProject, Capability::EditProject];

    pub(super) fn name(self) -> &'static str {
        match self {
            Capability::ReadProject => "read_project",
            Capability::EditProject => "edit_project",
        }
    }
}

/// Requests that ended at a limit, kept to answer them at once when they come again.
const MAX_FAILED: usize = 64;

/// A file of the plugin by its name.
pub(super) type ReadFile<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, String>;

/// What the requests of a plugin may use. An event comes with every change and a check before a deletion keeps the user
/// waiting: they get less fuel, for about the time a program has for them. Reading a project takes about 9 billion a
/// second, an endless loop one: the check before a deletion ends after [`REMOVAL_TIMEOUT`] too.
#[derive(Clone, Copy)]
struct Budget {
    limits: Limits,
    event: u64,
    removal: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Budget { limits: Limits::default(), event: 30_000_000_000, removal: 20_000_000_000 }
    }
}

impl Budget {
    /// The limits of a request with the method `method`.
    fn of(&self, method: &Value) -> Limits {
        let fuel = match method.as_str() {
            Some("event" | "events") => self.event,
            Some("before_removal") => self.removal,
            _ => u64::MAX,
        };
        Limits { fuel: self.limits.fuel.min(fuel), ..self.limits }
    }
}

struct Guest {
    sandbox: Sandbox,
    budget: Budget,
    capabilities: Vec<Capability>,
    /// The hashes of the requests that ended at a limit: the module would end there again. Held while a request runs, so
    /// that checks running in parallel do not multiply the memory of the plugin.
    failed: Mutex<HashMap<u64, Error>>,
}

/// The capabilities named in a manifest with the module `file`, refused when it breaks a rule of WASM plugins.
pub(super) fn rules(file: &str, run: &[String], capabilities: &[String]) -> Result<Vec<Capability>, String> {
    if !run.is_empty() {
        return Err(tr_fmt!("Name either '{}' or '{}', not both", "run", "wasm"));
    }
    // A name only: a path could lead out of the folder, to another computer too. The digest of the plugin leaves out `.git`
    // and the signature, which the ending rules out.
    if file.contains(['/', '\\', ':']) || !file.to_ascii_lowercase().ends_with(".wasm") {
        return Err(tr_fmt!("'{}' must be the name of a .wasm file in the plugin folder", "wasm"));
    }
    let known = |name: &String| {
        let found = Capability::ALL.into_iter().find(|c| c.name() == name);
        found.ok_or_else(|| coded(ErrorKind::NeedsUpgrade, tr_fmt!("Unknown capability {}: the plugin needs a newer OpenECraft", name)))
    };
    capabilities.iter().map(known).collect()
}

/// The transport to the module `file` of the plugin whose files `read` gives.
pub(super) fn transport(read: ReadFile, file: &str, run: &[String], capabilities: &[String]) -> Result<Transport, String> {
    let capabilities = rules(file, run, capabilities)?;
    guest(&read(file)?, Budget::default(), capabilities)
}

fn guest(wasm: &[u8], budget: Budget, capabilities: Vec<Capability>) -> Result<Transport, String> {
    let sandbox = Sandbox::open(wasm, budget.limits).map_err(|e| message(&e, &budget.limits))?;
    let guest = Guest { sandbox, budget, capabilities, failed: Default::default() };
    Ok(Arc::new(move |request: &Value| guest.ask(request)))
}

impl Guest {
    fn ask(&self, request: &Value) -> Result<Value, String> {
        if !request["project"].is_null() {
            self.may(Capability::ReadProject)?;
        }
        let answer: Value = serde_json::from_slice(&self.answer(request)?).map_err(|e| tr_fmt!("Invalid answer of the plugin: {}", e))?;
        match request["method"].as_str() {
            Some("describe") if answer.get("error").is_none() => self.described(&answer)?,
            Some("list_reports") => {
                for r in answer["reports"].as_array().into_iter().flatten() {
                    reads(&r["name"], &r["reads"])?;
                }
            }
            Some("command") if !answer["project"].is_null() => self.may(Capability::EditProject)?,
            Some("apply" | "merge") => self.may(Capability::EditProject)?,
            _ => {}
        }
        Ok(answer)
    }

    fn answer(&self, request: &Value) -> Result<Vec<u8>, String> {
        let removal = request["method"] == "before_removal";
        let limits = self.budget.of(&request["method"]);
        let request = request.to_string();
        let mut hash = DefaultHasher::new();
        request.hash(&mut hash);
        let hash = hash.finish();
        // The user waits for a deletion: the time of a program, the wait for a running check in it. Its answer is not
        // kept, so the clock may end it: not the one of std, which panics in the browser.
        let start = now_ms();
        let late = || removal && now_ms().saturating_sub(start) > REMOVAL_TIMEOUT.as_millis() as u64;
        let too_late = || coded(ErrorKind::Cancelled, tr_fmt!("The plugin did not answer within {} s and was stopped", REMOVAL_TIMEOUT.as_secs()));
        let mut failed = if removal { self.free_until(&late).ok_or_else(too_late)? } else { self.failed.lock().unwrap_or_else(|e| e.into_inner()) };
        if let Some(e) = failed.get(&hash) {
            return Err(message(e, &limits));
        }
        self.sandbox.ask_within(request.as_bytes(), limits.fuel, &|| late() || cancel::cancelled()).map_err(|e| {
            let text = match e {
                Error::Cancelled if late() => too_late(),
                _ => message(&e, &limits),
            };
            if matches!(e, Error::Fuel | Error::Memory) {
                if failed.len() >= MAX_FAILED {
                    failed.clear();
                }
                failed.insert(hash, e);
            }
            text
        })
    }

    /// [`Guest::failed`] once no request runs any more; none when `late` says so before.
    fn free_until(&self, late: &dyn Fn() -> bool) -> Option<MutexGuard<'_, HashMap<u64, Error>>> {
        loop {
            match self.failed.try_lock() {
                Ok(free) => return Some(free),
                Err(TryLockError::Poisoned(e)) => return Some(e.into_inner()),
                Err(TryLockError::WouldBlock) if late() => return None,
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }

    fn may(&self, capability: Capability) -> Result<(), String> {
        if self.capabilities.contains(&capability) {
            return Ok(());
        }
        Err(coded(ErrorKind::Refused, tr_fmt!("The plugin must declare the capability {} in plugin.json", capability.name())))
    }

    /// Whether the plugin may offer what it describes.
    fn described(&self, answer: &Value) -> Result<(), String> {
        for list in ["checks", "reports", "report_steps"] {
            for entry in answer[list].as_array().into_iter().flatten() {
                reads(&entry["name"], &entry["reads"])?;
            }
        }
        let d: Description = decode(answer.clone())?;
        let project = d.commands.iter().any(|c| c.needs_project) || d.report_source || !(d.operations.is_empty() && d.before_removal.is_empty() && d.checks.is_empty() && d.reports.is_empty() && d.report_steps.is_empty() && d.exporters.is_empty() && d.panes.is_empty() && d.prompts.is_empty());
        if project {
            self.may(Capability::ReadProject)?;
        }
        let edits = d.events.iter().any(|e| matches!(e, EventDesc::Of { edits: true, .. }));
        if edits || !(d.operations.is_empty() && d.mergers.is_empty()) || d.commands.iter().any(|c| c.effect != Effect::Read) {
            self.may(Capability::EditProject)?;
        }
        // Both need something that goes on between the requests: a program, a thread that waits.
        if !d.plc_gateways.is_empty() {
            return Err(tr_fmt!("A WASM plugin cannot offer '{}'", "plc_gateways"));
        }
        if d.events.iter().any(|e| matches!(e, EventDesc::Of { interval: Some(_), .. })) {
            return Err(tr_fmt!("A WASM plugin cannot offer '{}'", "interval"));
        }
        Ok(())
    }
}

/// Refuses the entry `name` when it does not say what it reads.
fn reads(name: &Value, reads: &Value) -> Result<(), String> {
    let names: Vec<String> = serde_json::from_value(reads.clone()).unwrap_or_default();
    match project_areas(&names) {
        Some(_) => Ok(()),
        None => Err(tr_fmt!("'{}' of a WASM plugin must say in 'reads' what it reads: {}", name.as_str().unwrap_or_default(), "layout, parts, pages, rest")),
    }
}

/// The error in the language of the user, with its kind.
fn message(e: &Error, limits: &Limits) -> String {
    let less = || openecraft_i18n::tr("It gets less of the project with fewer 'reads' or with \"graphics\": false.");
    match e {
        Error::TooLarge => tr_fmt!("The WASM module is larger than {} MB", limits.module >> 20),
        Error::Invalid(reason) => tr_fmt!("The WASM module cannot be loaded: {}", reason),
        Error::Imports(names) => coded(ErrorKind::Refused, tr_fmt!("The WASM module asks for {}: plugins in the sandbox reach no files, no network and no clock", names.join(", "))),
        Error::Interface(name) => tr_fmt!("The WASM module does not follow the plugin interface: {}", name),
        Error::Fuel => coded(ErrorKind::Cancelled, tr_fmt!("The plugin did not finish within the limit of {} billion steps and was stopped. {}", limits.fuel as f64 / 1e9, less())),
        Error::Memory => coded(ErrorKind::Cancelled, tr_fmt!("The plugin needs more memory than the limit of {} MB and was stopped. {}", limits.memory >> 20, less())),
        Error::Cancelled => coded(ErrorKind::Cancelled, openecraft_i18n::tr("Cancelled").to_string()),
        Error::Stopped(reason) => tr_fmt!("The plugin stopped with an error: {}", reason),
    }
}

/// Has the entries of a WASM plugin get only what they declared also where they run outside the queries (a check of some
/// pages, a run that keeps nothing), so that both give the same.
pub(super) fn narrow(reg: &mut Registry) {
    reg.checks.iter_mut().for_each(narrow_check);
    reg.reports.iter_mut().for_each(narrow_report);
    for source in &mut reg.report_sources {
        let all = source.clone();
        *source = Arc::new(move |prj, steps| {
            let mut reports = all(prj, steps);
            reports.iter_mut().for_each(narrow_report);
            reports
        });
    }
}

fn narrow_check(c: &mut Check) {
    let Reads::Declared(d) = &c.reads else { return };
    let declared = d.run.clone();
    c.run = Arc::new(move |prj, an| declared(&Reader::plain(prj, an)));
    if let Some(some) = c.pages.take() {
        let areas = d.areas.clone();
        c.pages = Some(Arc::new(move |prj, an, pages| some(&Reader::plain(prj, an).view(&areas), an, pages)));
    }
}

fn narrow_report(r: &mut Report) {
    if let Some(declared) = r.reads.clone() {
        r.run = Arc::new(move |prj, an| declared(&Reader::plain(prj, an)));
    }
}

#[cfg(test)]
mod tests;
