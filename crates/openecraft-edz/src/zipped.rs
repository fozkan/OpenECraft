//! ZIP archives chosen as parts file, as manufacturers offer them for download. The files
//! inside decide what an archive is: with a bill of materials it is an enclosure package
//! ([`crate::package`]), otherwise its EDZ files, EPLAN parts XML (with the macros and
//! pictures beside it), BMEcat, CSV and JSON files are read as if they were chosen
//! themselves. Of a part in several of them the first is taken, in this order. ZIP
//! archives inside are not opened, except EDZ files written as ZIP.

use crate::archive::{file_name, read_files, text, unpack_with_limit, Edz, MACRO_EXTENSIONS, MAX_UNPACKED};
use crate::package::{self, StepReader};
use openecraft_core::symlib::UserSymbol;
use openecraft_core::zip;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::Manufacturers;
use std::collections::HashSet;

/// Most files an archive may have.
pub const MAX_FILES: usize = 10_000;

/// Names an error lists, and characters of each.
const LISTED: usize = 5;
const NAME_CHARS: usize = 60;

/// The archive has a bill of materials: the package of an enclosure configurator.
pub(crate) fn is_package(bytes: &[u8]) -> bool {
    zip::names(bytes).is_ok_and(|names| names.iter().any(|n| package::is_bill_of_materials(n)))
}

/// Reads the parts of a ZIP archive that is no EDZ file ([`package::is_zip`]); `step` reads
/// the STEP model of an enclosure package, `mappings` are the definitions of symbols the
/// macros only name, `makers` the manufacturers of the parts database.
pub fn read(bytes: &[u8], step: Option<StepReader>, mappings: &[UserSymbol], makers: &Manufacturers) -> Result<Edz, String> {
    read_with_limit(bytes, step, mappings, makers, MAX_UNPACKED)
}

fn extension(path: &str) -> String {
    file_name(path).rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// The names of the files as an error lists them.
fn listed<'a>(paths: impl Iterator<Item = &'a str>) -> String {
    let mut names: Vec<String> = paths.map(file_name).filter(|n| !n.is_empty()).take(LISTED + 1).map(|n| n.chars().take(NAME_CHARS).collect()).collect();
    if names.len() > LISTED {
        names[LISTED] = "…".into();
    }
    names.join(", ")
}

/// The parts read so far and their numbers.
#[derive(Default)]
struct Found {
    edz: Edz,
    numbers: HashSet<String>,
}

impl Found {
    fn add(&mut self, mut edz: Edz) {
        edz.parts.retain(|p| !p.number.is_empty() && !self.numbers.contains(&p.number));
        edz.files.retain(|f| !self.numbers.contains(&f.part));
        self.numbers.extend(edz.parts.iter().map(|p| p.number.clone()));
        self.edz.parts.append(&mut edz.parts);
        self.edz.files.append(&mut edz.files);
    }
}

/// `limit`: the most the archive and the EDZ files in it may unpack to together.
fn read_with_limit(bytes: &[u8], step: Option<StepReader>, mappings: &[UserSymbol], makers: &Manufacturers, limit: u64) -> Result<Edz, String> {
    let names = zip::names(bytes)?;
    if names.len() > MAX_FILES {
        return Err(tr_fmt!("The ZIP archive has more than {} files", MAX_FILES));
    }
    if names.iter().any(|n| package::is_bill_of_materials(n)) {
        return package::read(bytes, step, makers);
    }
    let is_macro = |path: &str| MACRO_EXTENSIONS.contains(&extension(path).as_str());
    let wanted = |path: &str| is_macro(path) || matches!(extension(path).as_str(), "edz" | "xml" | "csv" | "json" | "png" | "jpg" | "jpeg");
    let files = zip::read_zip_where(bytes, limit as usize, &wanted)?;
    let mut left = limit - files.iter().map(|(_, data)| data.len() as u64).sum::<u64>();
    let mut found = Found::default();
    // EPLAN parts XML with its companions, at the paths an EDZ file has them.
    let mut eplan = Vec::new();
    let (mut has_parts, mut bmecat, mut tables) = (false, Vec::new(), Vec::new());
    for (path, data) in files {
        let name = file_name(&path);
        let named = |e: String| format!("{name}: {e}");
        match extension(&path).as_str() {
            "edz" if crate::is_edz(&data) => {
                let inside = unpack_with_limit(&data, left).map_err(named)?;
                left -= inside.iter().map(|(_, data)| data.len() as u64).sum::<u64>();
                found.add(read_files(inside, mappings, makers).map_err(named)?);
            }
            "xml" => {
                let content = text(&data);
                if openecraft_parts::is_bmecat(&content) {
                    bmecat.push((name.to_string(), content));
                } else if openecraft_parts::is_eplan_xml(&content) || content.contains("<partsmanagement") {
                    has_parts |= openecraft_parts::is_eplan_xml(&content);
                    eplan.push((format!("items/partxml/{name}"), data));
                }
            }
            "csv" | "json" => tables.push((name.to_string(), text(&data))),
            "png" | "jpg" | "jpeg" => eplan.push((format!("items/picture/{name}"), data)),
            _ if is_macro(&path) => eplan.push((format!("items/macro/{name}"), data)),
            _ => {}
        }
    }
    if has_parts {
        let documents = listed(eplan.iter().map(|(path, _)| path.as_str()).filter(|path| extension(path) == "xml"));
        found.add(read_files(eplan, mappings, makers).map_err(|e| format!("{documents}: {e}"))?);
    }
    for (name, content) in bmecat {
        let parts = openecraft_parts::import(&content).map_err(|e| format!("{name}: {e}"))?;
        found.add(Edz { parts, files: Vec::new() });
    }
    // A CSV or JSON file may be anything: one that is no parts file matters only without other parts.
    let mut error = None;
    for (name, content) in tables {
        match openecraft_parts::import(&content) {
            Ok(parts) => found.add(Edz { parts, files: Vec::new() }),
            Err(e) => error = error.or(Some(format!("{name}: {e}"))),
        }
    }
    if !found.edz.parts.is_empty() {
        return Ok(found.edz);
    }
    let macros = listed(names.iter().map(String::as_str).filter(|n| is_macro(n)));
    if !macros.is_empty() {
        return Err(tr_fmt!("The ZIP archive holds EPLAN macros but no parts data: {}. A macro is the drawing of a part, not the part itself. Import the EDZ file or the parts XML of the part, or unpack the macro and import it as symbol library.", macros));
    }
    if let Some(error) = error {
        return Err(error);
    }
    let files = listed(names.iter().map(String::as_str));
    if files.is_empty() {
        return Err(tr("The ZIP archive is empty").to_string());
    }
    Err(tr_fmt!("The ZIP archive holds no parts data (EDZ, EPLAN XML, BMEcat, CSV or JSON), only: {}", files))
}

#[cfg(test)]
mod tests;
