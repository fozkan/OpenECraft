//! The NC data of the sheets as files: which sheet an export is asked for, and all sheets in one ZIP file.

use crate::model::Project;
use crate::panel::Sheet;
use crate::production::{nc_dxf::file_name, sheet_holes, sheet_openings, sheets};
use crate::zip::ZipWriter;
use openecraft_i18n::{tr, tr_fmt};

/// The enclosure an export is asked for: the named one, else the only one of the project.
pub fn enclosure(prj: &Project, name: Option<&str>) -> Result<usize, String> {
    if let Some(n) = name {
        return cabinets(prj).find(|&i| prj.layout.enclosures[i].name == n).ok_or_else(|| tr_fmt!("No enclosure named {}", n));
    }
    let mut all = cabinets(prj);
    match (all.next(), all.next()) {
        (Some(i), None) => Ok(i),
        (None, _) => Err(tr("No enclosure in the panel layout yet.").to_string()),
        _ => Err(tr("The project has several enclosures: name one").to_string()),
    }
}

/// The enclosures that are made: all but the rooms.
fn cabinets(prj: &Project) -> impl Iterator<Item = usize> + '_ {
    (0..prj.layout.enclosures.len()).filter(|&i| !prj.layout.enclosures[i].is_room())
}

/// The sheets of an enclosure that have a hole or a cutout.
pub fn drilled_sheets(prj: &Project, enc: usize) -> Vec<Sheet> {
    let e = &prj.layout.enclosures[enc];
    sheets(e).into_iter().filter(|s| !sheet_holes(e, &prj.parts, *s).is_empty() || !sheet_openings(e, &prj.parts, *s).is_empty()).collect()
}

/// The files `write` makes of all sheets with a hole or a cutout, of one enclosure or of all, in a ZIP file.
pub fn zip(prj: &Project, name: Option<&str>, extension: &str, write: impl Fn(usize, Sheet) -> Result<Vec<u8>, String>) -> Result<Vec<u8>, String> {
    let chosen = match name {
        Some(_) => vec![enclosure(prj, name)?],
        None => cabinets(prj).collect(),
    };
    let list: Vec<(usize, Sheet)> = chosen.into_iter().flat_map(|i| drilled_sheets(prj, i).into_iter().map(move |s| (i, s))).collect();
    if list.is_empty() {
        return Err(match name {
            Some(n) => tr_fmt!("{} has nothing to manufacture", n),
            None => tr("No enclosure has a hole or a cutout").to_string(),
        });
    }
    // Without a date: the same sheets give the same file.
    let mut zip = ZipWriter::new("");
    let mut names = std::collections::BTreeSet::new();
    for (enc, sheet) in list {
        // A file name without the face is the same for every sheet.
        let base = file_name(prj, enc, sheet);
        let free = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}_{n}"))).find(|n| names.insert(n.to_lowercase())).unwrap_or(base);
        zip.add(&format!("{free}.{extension}"), &write(enc, sheet)?);
    }
    Ok(zip.finish())
}

#[cfg(test)]
mod tests;
