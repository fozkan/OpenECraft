//! Hand-off to the manufacturing machines: the programs of an enclosure (each face on
//! its machine, the copper bars on the busbar machine) as a job with a manifest. A
//! released job keeps the checksums of its programs, so that changes of the layout
//! after the hand-off are found.

use super::{bars, checksum, machines, nc_files, post, program_names, strategy, template};
use crate::model::Project;
use crate::panel::Sheet;
use crate::production::SheetExt;
use crate::zip::ZipWriter;
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};
pub use crate::model::manufacturing::{Job, Program, ProgramRef};

fn has_bars(prj: &Project, enc: usize) -> bool {
    bars::pieces(prj).iter().any(|p| p.enclosure == prj.layout.enclosures[enc].name)
}

/// The enclosure has [`programs`]; where only some items are made any may have, so that its programs are named apart.
pub(super) fn is_machined(prj: &Project, enc: usize) -> bool {
    !prj.layout.enclosures[enc].is_room() && (prj.layout.manufacturing.only.is_some() || !nc_files::drilled_sheets(prj, enc).is_empty() || has_bars(prj, enc))
}

/// The programs of an enclosure: one per sheet with machining (a face, each leaf of a
/// door of several leaves), a second one behind it for the holding tabs it leaves where the
/// strategy asks for that, and one for its copper bars and busbar systems; none for a
/// room (rooms are not machined).
pub fn programs(prj: &Project, enc: usize) -> Result<Vec<Program>, String> {
    let mut v = Vec::new();
    if prj.layout.enclosures[enc].is_room() {
        return Ok(v);
    }
    for sheet in nc_files::drilled_sheets(prj, enc) {
        v.extend(sheet_programs(prj, enc, sheet)?);
    }
    v.extend(bar_program(prj, enc)?);
    Ok(v)
}

/// The program of a sheet on the machine of its face, and behind it the one for the holding tabs it leaves.
pub fn sheet_programs(prj: &Project, enc: usize, sheet: Sheet) -> Result<Vec<Program>, String> {
    let mf = &prj.layout.manufacturing;
    let e = &prj.layout.enclosures[enc];
    let m = machines::get(prj, mf.machine_of(sheet.face))?;
    template::check(&m)?;
    program_names::check(&m)?;
    let plan = strategy::plan(prj, enc, sheet, &m, &mf.strategy);
    // Where the machine cannot have one, the plan says why.
    let rework = if mf.strategy.rework { plan.rework(prj, &m).ok().flatten() } else { None };
    let all = std::iter::once(plan).chain(rework).map(|plan| {
        let content = post::program(&plan, &m);
        Program { name: post::file_name(&plan, &m), machine: m.id.clone(), face: Some(sheet.face), leaf: sheet.leaf, sheet: sheet.key(e), rework: plan.is_rework(), operations: plan.ops.len(), tabs: plan.tabs(), tool_changes: plan.tool_changes, time: plan.time, factor: m.time_factor, problems: plan.problems, other_size: plan.other_size, assumed: plan.assumed, content }
    });
    Ok(all.collect())
}

/// The program of the copper bars and busbar systems of an enclosure; none without any.
pub fn bar_program(prj: &Project, enc: usize) -> Result<Option<Program>, String> {
    if !has_bars(prj, enc) {
        return Ok(None);
    }
    let m = machines::get(prj, &prj.layout.manufacturing.bar_machine)?;
    program_names::check(&m)?;
    let (content, mut problems) = bars::program(prj, &m, Some(&prj.layout.enclosures[enc].name));
    let operations = content.lines().count().saturating_sub(1);
    let time = operations as f32 * m.hit_time * m.time_factor.max(0.01);
    let (name, renamed) = program_names::name(prj, enc, None, &m);
    let name = format!("{name}.{}", m.dialect.extension());
    problems.extend(renamed);
    Ok(Some(Program { name, machine: m.id.clone(), face: None, leaf: None, sheet: "bars".into(), rework: false, operations, tabs: 0, tool_changes: 0, time, factor: m.time_factor, problems, other_size: Vec::new(), assumed: Vec::new(), content }))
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

/// The programs of all enclosures; rooms have none.
fn all_programs(prj: &Project) -> Result<Vec<Program>, String> {
    let each = (0..prj.layout.enclosures.len()).map(|enc| programs(prj, enc));
    Ok(each.collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect())
}

/// Package of all enclosures (not released as a job).
pub fn package_all(prj: &Project) -> Result<Value, String> {
    Ok(package(prj, None, &all_programs(prj)?))
}

/// The programs of one enclosure, or of all, as they are handed off, in a ZIP file. Those of a selection, of the sheets of
/// `faces` ([`nc_files::chosen`]) or of some items ([`nc_files::only`]), are without the copper bars.
pub fn zip(prj: &Project, enclosure: Option<&str>, faces: Option<&str>) -> Result<Vec<u8>, String> {
    let list = match enclosure {
        _ if faces.is_some() || prj.layout.manufacturing.only.is_some() => {
            let each = nc_files::chosen(prj, enclosure, faces)?.into_iter().map(|(enc, sheet)| sheet_programs(prj, enc, sheet));
            each.collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect()
        }
        Some(_) => programs(prj, nc_files::enclosure(prj, enclosure)?)?,
        None => all_programs(prj)?,
    };
    if list.is_empty() {
        return Err(match enclosure {
            Some(name) => tr_fmt!("{} has nothing to manufacture", name),
            None => tr("No enclosure has a hole or a cutout").to_string(),
        });
    }
    // Without a date: the same programs give the same file.
    let mut zip = ZipWriter::new("");
    for p in &list {
        zip.add(&p.name, p.content.as_bytes());
    }
    Ok(zip.finish())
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
