//! The NC data of the sheets as files: which sheets and items an export is asked for, and the sheets in one ZIP file.

use crate::model::Project;
use crate::panel::Sheet;
use crate::production::{nc_dxf::file_name, sheet_holes, sheet_openings, sheets, SheetExt};
use crate::zip::ZipWriter;
use openecraft_i18n::{tr, tr_fmt};
use std::borrow::Cow;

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
    sheets(e).into_iter().filter(|s| !sheet_holes(e, prj, *s).is_empty() || !sheet_openings(e, prj, *s).is_empty()).collect()
}

/// The entries of a list separated by commas.
fn entries(list: &str) -> impl Iterator<Item = &str> {
    list.split(',').map(str::trim).filter(|s| !s.is_empty())
}

/// The project with only the holes and cutouts of `items` to make (ids or device tags, separated by commas), by the
/// switches of the items and surfaces as ever: a copy for an export, not to be stored. Without `items` the project itself.
pub fn only<'a>(prj: &'a Project, items: Option<&str>) -> Result<Cow<'a, Project>, String> {
    let Some(items) = items else { return Ok(Cow::Borrowed(prj)) };
    let mut ids = std::collections::BTreeSet::new();
    for key in entries(items) {
        let id = key.parse::<u64>().ok();
        let found: Vec<u64> = cabinets(prj).flat_map(|i| prj.layout.enclosures[i].items.iter()).filter(|it| Some(it.id) == id || it.tag == key).map(|it| it.id).collect();
        if found.is_empty() {
            return Err(tr_fmt!("No item {}", key));
        }
        ids.extend(found);
    }
    let mut out = prj.clone();
    out.layout.manufacturing.only = Some(ids);
    Ok(Cow::Owned(out))
}

/// The sheets with a hole or a cutout of one enclosure or of all, only those of `faces` if given: keys of sheets or faces
/// (`door`: each of its leaves, `plane`: every mounting plane), separated by commas. An error without any.
pub(super) fn chosen(prj: &Project, name: Option<&str>, faces: Option<&str>) -> Result<Vec<(usize, Sheet)>, String> {
    let from: Vec<usize> = match name {
        Some(_) => vec![enclosure(prj, name)?],
        None => cabinets(prj).collect(),
    };
    let keys: Option<Vec<String>> = faces.map(|f| entries(f).map(str::to_lowercase).collect());
    let is = |i: usize, s: Sheet, key: &str| s.face.key() == key || s.key(&prj.layout.enclosures[i]) == key;
    for key in keys.iter().flatten() {
        if !from.iter().any(|&i| sheets(&prj.layout.enclosures[i]).into_iter().any(|s| is(i, s, key))) {
            return Err(tr_fmt!("Unknown face {}", key));
        }
    }
    let all = from.into_iter().flat_map(|i| drilled_sheets(prj, i).into_iter().map(move |s| (i, s)));
    let list: Vec<(usize, Sheet)> = all.filter(|(i, s)| keys.as_ref().is_none_or(|keys| keys.iter().any(|key| is(*i, *s, key)))).collect();
    if !list.is_empty() {
        return Ok(list);
    }
    Err(match name {
        _ if faces.is_some() || prj.layout.manufacturing.only.is_some() => tr("The selection has no hole or cutout to make").to_string(),
        Some(n) => tr_fmt!("{} has nothing to manufacture", n),
        None => tr("No enclosure has a hole or a cutout").to_string(),
    })
}

/// The files `write` makes of the sheets with a hole or a cutout, of one enclosure or of all, or only of some faces
/// ([`chosen`]), in a ZIP file.
pub fn zip(prj: &Project, name: Option<&str>, faces: Option<&str>, extension: &str, write: impl Fn(usize, Sheet) -> Result<Vec<u8>, String>) -> Result<Vec<u8>, String> {
    let list = chosen(prj, name, faces)?;
    let files = list.into_iter().map(|(enc, sheet)| Ok((file_name(prj, enc, sheet), write(enc, sheet)?))).collect::<Result<Vec<_>, String>>()?;
    Ok(pack(files, extension))
}

/// Files (name without extension, content) in a ZIP file, numbered where a name comes again: one without the face is the
/// same for every sheet.
pub(crate) fn pack(files: Vec<(String, Vec<u8>)>, extension: &str) -> Vec<u8> {
    // Without a date: the same files give the same ZIP file.
    let mut zip = ZipWriter::new("");
    let mut names = std::collections::BTreeSet::new();
    for (base, content) in files {
        let free = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}_{n}"))).find(|n| names.insert(n.to_lowercase())).unwrap_or(base);
        zip.add(&format!("{free}.{extension}"), &content);
    }
    zip.finish()
}

#[cfg(test)]
mod tests;
