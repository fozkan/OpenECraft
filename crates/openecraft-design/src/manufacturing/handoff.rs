//! Hand-off to the manufacturing machines: the programs of an enclosure (each face on
//! its machine, the copper bars on the busbar machine) as a job with a manifest. A
//! released job keeps the checksums of its programs, so that changes of the layout
//! after the hand-off are found.

use super::{bars, checksum, machines, post, program_names, strategy, template};
use crate::model::Project;
use crate::panel::Sheet;
use crate::production::SheetExt;
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};
pub use crate::model::manufacturing::{Job, Program, ProgramRef};

/// The sheets of an enclosure with machining.
fn cut_sheets(prj: &Project, enc: usize) -> impl Iterator<Item = Sheet> + '_ {
    let e = &prj.layout.enclosures[enc];
    let cut = |s: &Sheet| !crate::production::sheet_holes(e, &prj.parts, *s).is_empty() || !crate::production::sheet_openings(e, &prj.parts, *s).is_empty();
    crate::production::sheets(e).into_iter().filter(cut)
}

fn has_bars(prj: &Project, enc: usize) -> bool {
    bars::pieces(prj).iter().any(|p| p.enclosure == prj.layout.enclosures[enc].name)
}

/// The enclosure has [`programs`].
pub(super) fn is_machined(prj: &Project, enc: usize) -> bool {
    !prj.layout.enclosures[enc].is_room() && (cut_sheets(prj, enc).next().is_some() || has_bars(prj, enc))
}

/// The programs of an enclosure: one per sheet with machining (a face, each leaf of a
/// door of several leaves), a second one behind it for the holding tabs it leaves where the
/// strategy asks for that, and one for its copper bars and busbar systems; none for a
/// room (rooms are not machined).
pub fn programs(prj: &Project, enc: usize) -> Result<Vec<Program>, String> {
    let mf = &prj.layout.manufacturing;
    let e = &prj.layout.enclosures[enc];
    let mut v = Vec::new();
    if e.is_room() {
        return Ok(v);
    }
    for sheet in cut_sheets(prj, enc) {
        let m = machines::get(prj, mf.machine_of(sheet.face))?;
        template::check(&m)?;
        program_names::check(&m)?;
        let plan = strategy::plan(prj, enc, sheet, &m, &mf.strategy);
        // Where the machine cannot have one, the plan says why.
        let rework = if mf.strategy.rework { plan.rework(prj, &m).ok().flatten() } else { None };
        for plan in std::iter::once(plan).chain(rework) {
            let content = post::program(&plan, &m);
            v.push(Program { name: post::file_name(&plan, &m), machine: m.id.clone(), face: Some(sheet.face), leaf: sheet.leaf, sheet: sheet.key(e), rework: plan.is_rework(), operations: plan.ops.len(), tool_changes: plan.tool_changes, time: plan.time, factor: m.time_factor, problems: plan.problems, other_size: plan.other_size, content });
        }
    }
    if has_bars(prj, enc) {
        let m = machines::get(prj, &mf.bar_machine)?;
        program_names::check(&m)?;
        let (content, mut problems) = bars::program(prj, &m, Some(&e.name));
        let operations = content.lines().count().saturating_sub(1);
        let time = operations as f32 * m.hit_time * m.time_factor.max(0.01);
        let (name, renamed) = program_names::name(prj, enc, None, &m);
        let name = format!("{name}.{}", m.dialect.extension());
        problems.extend(renamed);
        v.push(Program { name, machine: m.id.clone(), face: None, leaf: None, sheet: "bars".into(), rework: false, operations, tool_changes: 0, time, factor: m.time_factor, problems, other_size: Vec::new(), content });
    }
    Ok(v)
}

fn reference(p: &Program) -> ProgramRef {
    ProgramRef { name: p.name.clone(), machine: p.machine.clone(), face: p.sheet.clone(), operations: p.operations, time: p.time, factor: p.factor, checksum: checksum(&p.content) }
}

/// Releases the programs of an enclosure as a new job.
pub fn release(prj: &mut Project, enc: usize, date: &str) -> Result<(Job, Vec<Program>), String> {
    let list = programs(prj, enc)?;
    let e = &prj.layout.enclosures[enc];
    if list.is_empty() {
        return Err(tr_fmt!("{} has nothing to manufacture", e.name));
    }
    let jobs = &prj.layout.manufacturing.jobs;
    let stem = super::program_stem(prj, enc);
    let first = jobs.iter().filter(|j| j.enclosure == e.name).count() + 1;
    // An enclosure renamed or deleted since may have had the name.
    let id = (first..).map(|n| format!("{stem}-{n}")).find(|id| !jobs.iter().any(|j| j.id == *id)).unwrap_or_default();
    let job = Job { id, enclosure: e.name.clone(), date: date.into(), revision: prj.info.revision.clone(), programs: list.iter().map(reference).collect() };
    prj.layout.manufacturing.jobs.push(job.clone());
    Ok((job, list))
}

/// The package handed to the machines: manifest and programs.
pub fn package(prj: &Project, job: Option<&Job>, list: &[Program]) -> Value {
    let mut v = json!({
        "format": "openecraft-manufacturing/1",
        "project": prj.info.name,
        "revision": prj.info.revision,
        "programs": list.iter().map(|p| {
            let r = reference(p);
            let mut v = json!({ "file": p.name, "machine": p.machine, "face": r.face, "operations": p.operations, "time_s": p.time.round(), "checksum": r.checksum, "problems": p.problems, "other_size": p.other_size, "content": p.content });
            if p.rework {
                v["rework"] = true.into();
                v["warning"] = tr(strategy::REWORK_WARNING).into();
            }
            v
        }).collect::<Vec<_>>(),
    });
    // A package handed off as a job names it; the plain export has no job.
    if let Some(j) = job {
        v["job"] = j.id.as_str().into();
        v["date"] = j.date.as_str().into();
    }
    v
}

/// Package of all enclosures (not released as a job); rooms are not machined.
pub fn package_all(prj: &Project) -> Result<Value, String> {
    let mut list = Vec::new();
    for enc in (0..prj.layout.enclosures.len()).filter(|&i| !prj.layout.enclosures[i].is_room()) {
        list.extend(programs(prj, enc)?);
    }
    Ok(package(prj, None, &list))
}

/// Latest job of each enclosure whose programs differ from the current layout: (job,
/// program file).
pub fn changed(prj: &Project) -> Vec<(String, String)> {
    let jobs = &prj.layout.manufacturing.jobs;
    let mut v = Vec::new();
    for (i, job) in jobs.iter().enumerate() {
        if jobs[i + 1..].iter().any(|j| j.enclosure == job.enclosure) {
            continue;
        }
        let Some(enc) = super::enclosure_index(prj, &job.enclosure) else { continue };
        let now: Vec<ProgramRef> = programs(prj, enc).map(|l| l.iter().map(reference).collect()).unwrap_or_default();
        for r in &job.programs {
            if !now.iter().any(|n| n.name == r.name && n.checksum == r.checksum) {
                v.push((job.id.clone(), r.name.clone()));
            }
        }
        for n in now.iter().filter(|n| !job.programs.iter().any(|r| r.name == n.name)) {
            v.push((job.id.clone(), n.name.clone()));
        }
    }
    v
}
