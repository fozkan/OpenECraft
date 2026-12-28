//! Part lifecycle: project parts that are phased out or discontinued (data portal),
//! as check, report and a command that changes devices over to the successors.

use crate::params::{optional, Args, Kind};
use crate::{Ctx, Registry, Table};
use crate::{Info, Plugin, Text};
use openecraft_core::ext::Check;
use openecraft_core::model::Project;
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::report_queries::Area;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_core::parts::portal::Lifecycle;
use serde_json::{json, Value};

pub struct PartLifecycle;

impl Plugin for PartLifecycle {
    fn info(&self) -> Info {
        Info {
            id: "part_lifecycle".into(),
            name: Text::Borrowed(tr_const!("Part lifecycle")),
            version: env!("CARGO_PKG_VERSION").into(),
            description: Text::Borrowed(tr_const!("Devices with parts that are phased out or discontinued, and their change to the successors")),
        }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.checks.push(Check::declared("part_lifecycle", tr_const!("Part lifecycle"), |prj| (used(prj), unused(prj)), |(used, unused)| issues(used).into_iter().chain(unused_issues(unused)).collect()).explained(tr_const!("The maker phases out or no longer makes a part of the project, so it may not be available when the panel is built or repaired. Fix: replace the part by the successor the message names or by another one that is still made.")));
        reg.report("part_lifecycle", tr_const!("Parts phased out or discontinued"), |prj, _| Ok(report(prj)))
            .reads(&[Area::Rest], None, |rd| Ok(report(&rd.view(&[Area::Rest]))))
            .command_ctx(
                "use_successor_parts",
                tr_const!("Changes devices with phased out or discontinued parts over to the successor parts (the successors must be project parts)"),
                vec![optional("number", Kind::Str, tr_const!("Only this part number"))],
                use_successors,
            );
        Ok(())
    }
}

fn report(prj: &Project) -> Table {
    let mut table = Table::new([tr_const!("Part number"), tr_const!("Lifecycle"), tr_const!("Successor"), tr_const!("Devices")]);
    for (number, lifecycle, successor, devices) in affected(prj) {
        table.push(vec![number, tr(lifecycle.title()).to_string(), successor, devices.join(", ")], None);
    }
    table
}

/// A used part that is not active: part number, lifecycle, successor, device tags.
type Affected = (String, Lifecycle, String, Vec<String>);

fn affected(prj: &Project) -> Vec<Affected> {
    let mut out = Vec::new();
    for p in prj.parts.iter().filter(|p| !p.lifecycle.is_active()) {
        let devices: Vec<String> = prj.devices.iter().filter(|(_, d)| d.parts.iter().any(|r| r.number == p.number)).map(|(tag, _)| tag.clone()).collect();
        if !devices.is_empty() {
            out.push((p.number.clone(), p.lifecycle, p.successor.clone(), devices));
        }
    }
    out
}

/// The [`affected`] parts with the library ID of the part and the ids of its devices, in their order.
fn used(prj: &Project) -> Vec<(Affected, String, Vec<u64>)> {
    let ids = |a: &Affected| a.3.iter().map(|tag| prj.device_id(tag).unwrap_or_default()).collect();
    affected(prj).into_iter().map(|a| (prj.library_id("part", &a.0), ids(&a), a)).map(|(part, devices, a)| (a, part, devices)).collect()
}

/// The discontinued parts of the project no device has: library ID, part number, successor.
fn unused(prj: &Project) -> Vec<(String, String, String)> {
    let used = |number: &str| prj.devices.values().any(|d| d.parts.iter().any(|r| r.number == number));
    let discontinued = prj.parts.iter().filter(|p| p.lifecycle == Lifecycle::Discontinued && !used(&p.number));
    discontinued.map(|p| (prj.library_id("part", &p.number), p.number.clone(), p.successor.clone())).collect()
}

fn unused_issues(unused: &[(String, String, String)]) -> Vec<Issue> {
    unused
        .iter()
        .map(|(id, number, successor)| {
            let found = match successor.is_empty() {
                true => openecraft_core::issue!(Severity::Warning, None, "Part {} is discontinued", number),
                false => openecraft_core::issue!(Severity::Warning, None, "Part {} is discontinued, successor {}", number, successor),
            };
            found.discriminated(id).of_parts([number.clone()])
        })
        .collect()
}

/// The key of a message is that of its device, part and lifecycle, not its text, which is that of the language.
fn issues(used: &[(Affected, String, Vec<u64>)]) -> Vec<Issue> {
    let mut out = Vec::new();
    for ((number, lifecycle, successor, devices), part, ids) in used {
        let severity = if *lifecycle == Lifecycle::Discontinued { Severity::Warning } else { Severity::Info };
        for (tag, id) in devices.iter().zip(ids) {
            let message = match (lifecycle, successor.is_empty()) {
                (Lifecycle::Discontinued, true) => tr_fmt!("{}: part {} is discontinued", tag, number),
                (Lifecycle::Discontinued, false) => tr_fmt!("{}: part {} is discontinued, successor {}", tag, number, successor),
                (_, true) => tr_fmt!("{}: part {} is being phased out", tag, number),
                (_, false) => tr_fmt!("{}: part {} is being phased out, successor {}", tag, number, successor),
            };
            // A device without an id is told apart by its tag.
            let by = if *id == 0 { format!("{part}|{lifecycle:?}|{tag}") } else { format!("{part}|{lifecycle:?}") };
            out.push(Issue::plain(severity, message, None).about([*id]).discriminated(by).of_parts([number.clone()]));
        }
    }
    out
}

fn use_successors(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let only = a.str("number");
        let mut changed = Vec::new();
        let mut missing = Vec::new();
        for (number, _, successor, devices) in affected(prj) {
            if only.is_some_and(|n| n != number) || successor.is_empty() {
                continue;
            }
            if !prj.parts.iter().any(|p| p.number == successor) {
                missing.push(successor);
                continue;
            }
            for tag in devices {
                if let Some(d) = prj.devices.get_mut(&tag) {
                    for r in d.parts.iter_mut().filter(|r| r.number == number) {
                        r.number = successor.clone();
                    }
                    changed.push(json!({ "device": tag, "old": number, "new": successor }));
                }
            }
        }
        missing.sort();
        missing.dedup();
        Ok(json!({ "changed": changed, "missing_successors": missing }))
    })
}

#[cfg(test)]
mod tests;
