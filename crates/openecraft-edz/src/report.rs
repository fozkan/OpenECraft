//! What an import made of a parts file: the facts the dialog after an import lists
//! (what each part got, what could not be read) and the technical details of a bug
//! report about it (the kind of the file, the files of an archive, the versions of
//! its macros). No UI; the texts are translated where they are shown, the details of
//! a bug report are English.

use crate::archive::{file_name, is_macro, text, unpack};
use openecraft_core::symlib::ema::Reference;
use openecraft_core::symlib::FrontViews;
use openecraft_i18n::{tr, tr_fmt, with_lang, Lang};
use openecraft_parts::Part;
use std::fmt::Write as _;

/// Files of an archive the details list, and characters of its manifest.
const LISTED_FILES: usize = 30;
const MANIFEST_CHARS: usize = 1200;
/// Characters of a text file the details begin with.
const TEXT_CHARS: usize = 300;
/// Parts the details of a bug report describe.
const DESCRIBED_PARTS: usize = 5;
/// Placements of a macro the details list for a problem.
const LISTED_PLACEMENTS: usize = 30;

/// What a parts file is, by its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An EDZ file as EPLAN writes it: a 7-Zip archive.
    Edz,
    /// An EDZ file written as ZIP archive.
    EdzZip,
    /// The ZIP package of an enclosure configurator.
    Package,
    /// Another ZIP archive ([`crate::zipped`]).
    Zip,
    EplanXml,
    Bmecat,
    Json,
    Csv,
    /// No text and no archive.
    Unknown,
}

impl Kind {
    pub fn of(bytes: &[u8]) -> Kind {
        if crate::is_edz(bytes) {
            return if bytes.starts_with(b"PK") { Kind::EdzZip } else { Kind::Edz };
        }
        if crate::package::is_zip(bytes) {
            return if crate::zipped::is_package(bytes) { Kind::Package } else { Kind::Zip };
        }
        let utf16 = bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]);
        if bytes.is_empty() || (!utf16 && std::str::from_utf8(bytes).is_err()) {
            return Kind::Unknown;
        }
        let content = text(bytes);
        let t = content.trim_start_matches('\u{feff}').trim_start();
        if openecraft_parts::is_bmecat(t) {
            Kind::Bmecat
        } else if openecraft_parts::is_eplan_xml(t) {
            Kind::EplanXml
        } else if t.starts_with(['{', '[']) {
            Kind::Json
        } else {
            Kind::Csv
        }
    }

    /// The name of the kind as the dialog shows it.
    pub fn title(self) -> String {
        match self {
            Kind::Edz => tr("EDZ archive (7-Zip)").into(),
            Kind::EdzZip => tr("EDZ archive (ZIP)").into(),
            Kind::Package => tr("ZIP package of an enclosure configurator").into(),
            Kind::Zip => tr("ZIP archive").into(),
            Kind::EplanXml => tr("EPLAN parts XML").into(),
            Kind::Bmecat => "BMEcat".into(),
            Kind::Json => "JSON".into(),
            Kind::Csv => "CSV".into(),
            Kind::Unknown => tr("Unknown format").into(),
        }
    }

    /// EPLAN data: its parts name the macros they are drawn with.
    fn eplan(self) -> bool {
        matches!(self, Kind::Edz | Kind::EdzZip | Kind::Package | Kind::Zip | Kind::EplanXml)
    }
}

/// The file an import read.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// The name of the file without its folders, empty when it has none.
    pub name: String,
    /// Bytes.
    pub size: usize,
    pub kind: Kind,
    /// What a bug report says about the file (Markdown, English).
    pub details: String,
}

impl Source {
    /// The facts of the file `path` with the content `bytes`.
    pub fn read(path: &str, bytes: &[u8]) -> Source {
        let (name, kind) = (file_name(path).to_string(), Kind::of(bytes));
        let details = file_details(&name, bytes, kind);
        Source { name, size: bytes.len(), kind, details }
    }
}

/// What a part got from the import.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Manufacturer(String),
    /// Width, height and depth (mm).
    Size([f32; 3]),
    Functions(usize),
    ConnectionPoints(usize),
    /// Holes of the drilling pattern.
    Holes(usize),
    Picture,
    /// The elements of the 2D front view, of the part or drawn from its EPLAN macro.
    FrontView { elements: usize, from_macro: bool },
    NoFrontView,
    Model { triangles: usize, size: [f32; 3] },
    NoModel,
    /// The representations of the EPLAN macro and how many of them the schematic uses.
    Macro { representations: usize, schematic: usize },
    Accessories(usize),
    /// Of the accessories, those the part does not work without.
    RequiredAccessories(usize),
    Components(usize),
}

impl Item {
    /// The part lacks it: the dialog shows it weak.
    pub fn missing(&self) -> bool {
        matches!(self, Item::NoFrontView | Item::NoModel)
    }

    pub fn text(&self) -> String {
        let mm = |v: f32| format!("{v:.1}");
        match self {
            Item::Manufacturer(name) => tr_fmt!("Manufacturer: {}", name),
            Item::Size([w, h, d]) => tr_fmt!("Size: {} × {} × {} mm", mm(*w), mm(*h), mm(*d)),
            Item::Functions(n) => tr_fmt!("Function templates: {}", n),
            Item::ConnectionPoints(n) => tr_fmt!("Connection points: {}", n),
            Item::Holes(n) => tr_fmt!("Drilling pattern: {} holes", n),
            Item::Picture => tr("Picture").into(),
            Item::FrontView { elements, from_macro: false } => tr_fmt!("2D front view: {} elements", elements),
            Item::FrontView { elements, from_macro: true } => tr_fmt!("2D front view from the EPLAN macro: {} elements", elements),
            Item::NoFrontView => tr("No 2D front view: a plain rectangle is drawn").into(),
            Item::Model { triangles, size: [w, h, d] } => tr_fmt!("3D model: {} triangles, {} × {} × {} mm", triangles, mm(*w), mm(*h), mm(*d)),
            Item::NoModel => tr("No 3D model: a box of the mounting dimensions is drawn").into(),
            Item::Macro { representations, schematic } => tr_fmt!("EPLAN macro: {} representations, {} of them for the schematic", representations, schematic),
            Item::Accessories(n) => tr_fmt!("Accessories: {}", n),
            Item::RequiredAccessories(n) => tr_fmt!("Required accessories: {}", n),
            Item::Components(n) => tr_fmt!("Components: {}", n),
        }
    }
}

/// A placement of the EPLAN macro that its symbols lack.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Missing {
    /// Type and variant of the representations that lack it (`1/0, 1/1`).
    pub representation: String,
    pub placement: Reference,
}

impl Missing {
    /// How many connections it stands for: one for each point the macro lists, at least one.
    fn connections(&self) -> usize {
        self.placement.designations.len().max(1)
    }

    /// The placements `part` lacks, those that several representations draw once and those
    /// with designations first.
    fn of(part: &Part) -> Vec<Missing> {
        let mut out: Vec<Missing> = Vec::new();
        for v in &part.eplan_variants {
            let representation = format!("{}/{}", v["function_type"], v["variant_id"]);
            // The placements of this representation, each met by one of those before it.
            let mut met = vec![false; out.len()];
            for r in v["unresolved"].as_array().into_iter().flatten() {
                let placement: Reference = serde_json::from_value(r.clone()).unwrap_or_default();
                match (0..met.len()).find(|&i| !met[i] && same(&out[i].placement, &placement)) {
                    Some(i) => {
                        met[i] = true;
                        let _ = write!(out[i].representation, ", {representation}");
                    }
                    None => out.push(Missing { representation: representation.clone(), placement }),
                }
            }
        }
        out.sort_by_key(|m| m.placement.points().is_empty());
        out
    }

    /// What is missing and why: device, connection points, library symbol, reason.
    pub fn text(&self) -> String {
        let r = &self.placement;
        let master = if r.names_symbol() { r.master.clone() } else { String::new() };
        let what: Vec<String> = [r.device.clone(), r.points().join(", "), master].into_iter().filter(|s| !s.is_empty()).collect();
        let mut what = what.join(" · ");
        if r.unnamed() > 1 {
            what = format!("{what} ({})", tr_fmt!("connection points without designation: {}", r.unnamed()));
        }
        if what.is_empty() {
            return r.why().to_string();
        }
        format!("{}: {}", what.trim_start(), r.why())
    }

    /// The same for a bug report (English), with what the macro says about the placement.
    fn details(&self) -> String {
        let r = &self.placement;
        let mut out = format!("representation {}, {}", self.representation, r.record);
        let unnamed = if r.unnamed() > 1 { r.unnamed().to_string() } else { String::new() };
        let facts = [("device", &r.device), ("points", &r.points().join(", ")), ("points without designation", &unnamed), ("descriptions", &r.descriptions.join(";")), ("symbol", &r.master), ("function", &r.function)];
        for (name, value) in facts {
            if value.chars().any(|c| !matches!(c, ';' | '/' | ' ')) {
                let _ = write!(out, ", {name} `{}`", value.replace('`', "'"));
            }
        }
        let _ = write!(out, ": {}", r.reason);
        out
    }
}

/// Whether two representations of a macro lack the same with `a` and `b`.
fn same(a: &Reference, b: &Reference) -> bool {
    let key = |r: &Reference| (r.device.clone(), r.points(), r.designations.len(), r.master.clone(), r.function.clone(), r.record.clone(), r.reason.clone());
    key(a) == key(b)
}

/// What the import could not read of a part.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// A macro file and why it was not read.
    Macro { file: String, error: String },
    /// Connections of the EPLAN macro its symbols lack.
    Unresolved(Vec<Missing>),
    /// Placements of the EPLAN macro without a connection that are not drawn.
    Undrawn(Vec<Missing>),
    /// The macro the part names is not in the file.
    MacroMissing(String),
    /// A macro file of the part is in the file but is no EPLAN macro this version reads.
    MacroUnreadable(String),
}

impl Problem {
    pub fn text(&self) -> String {
        match self {
            Problem::Macro { file, error } => tr_fmt!("The macro {} was not read completely: {}", file, error),
            Problem::Unresolved(list) => tr_fmt!("Connections of the EPLAN macro missing in its symbols: {}", list.iter().map(Missing::connections).sum::<usize>()),
            Problem::Undrawn(list) => tr_fmt!("Symbols of the EPLAN macro without connections that are not drawn: {}", list.len()),
            Problem::MacroMissing(name) => tr_fmt!("The EPLAN macro {} of the part is not in the file", name),
            Problem::MacroUnreadable(name) => tr_fmt!("The EPLAN macro {} of the part is in the file but is not a window macro this version can read", name),
        }
    }

    /// The placements the problem is about.
    pub fn missing(&self) -> &[Missing] {
        match self {
            Problem::Unresolved(list) | Problem::Undrawn(list) => list,
            _ => &[],
        }
    }
}

/// A part of an import: what it got and what could not be read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartFacts {
    pub number: String,
    pub description: String,
    pub items: Vec<Item>,
    pub problems: Vec<Problem>,
}

impl PartFacts {
    /// The facts of `part` as the import of a file of `kind` left it; `front_views`
    /// finds the front view of its EPLAN macro.
    pub fn of(part: &Part, kind: Kind, front_views: &FrontViews) -> PartFacts {
        let mut items = Vec::new();
        if !part.manufacturer.is_empty() {
            items.push(Item::Manufacturer(part.manufacturer.clone()));
        }
        if part.width > 0.0 && part.height > 0.0 {
            items.push(Item::Size([part.width, part.height, part.depth]));
        }
        let counted = [
            (part.functions.len(), Item::Functions as fn(usize) -> Item),
            (part.connection_points.len(), Item::ConnectionPoints),
            (part.mounting_data.holes.len(), Item::Holes),
        ];
        items.extend(counted.into_iter().filter(|(n, _)| *n > 0).map(|(n, item)| item(n)));
        if !part.picture.is_empty() {
            items.push(Item::Picture);
        }
        let symbols = || part.eplan_variants.iter().filter(|v| v["symbol"].is_object());
        let representations = symbols().count();
        if representations > 0 {
            let schematic = symbols().filter(|v| matches!(v["function_type"].as_u64(), Some(1 | 2))).count();
            items.push(Item::Macro { representations, schematic });
        }
        items.push(match (&part.model_2d, front_views(part)) {
            (Some(own), _) => Item::FrontView { elements: own.prims.len(), from_macro: false },
            (None, Some(drawn)) => Item::FrontView { elements: drawn.prims.len(), from_macro: true },
            (None, None) => Item::NoFrontView,
        });
        items.push(match &part.model_3d {
            Some(mesh) => Item::Model { triangles: mesh.triangles.len(), size: mesh.size() },
            None => Item::NoModel,
        });
        if !part.accessories.is_empty() {
            items.push(Item::Accessories(part.accessories.len()));
        }
        if !part.required_accessories.is_empty() {
            items.push(Item::RequiredAccessories(part.required_accessories.len()));
        }
        if !part.components.is_empty() {
            items.push(Item::Components(part.components.len()));
        }

        let mut problems: Vec<Problem> = part
            .eplan_variants
            .iter()
            .filter_map(|v| {
                let file = v["source"].as_str().unwrap_or_default().to_string();
                if v["unreadable"] == true {
                    return Some(Problem::MacroUnreadable(file));
                }
                Some(Problem::Macro { file, error: v["error"].as_str()?.to_string() })
            })
            .collect();
        let (undrawn, unresolved): (Vec<_>, Vec<_>) = Missing::of(part).into_iter().partition(|m| m.placement.drawing_only);
        if !unresolved.is_empty() {
            problems.push(Problem::Unresolved(unresolved));
        }
        if !undrawn.is_empty() {
            problems.push(Problem::Undrawn(undrawn));
        }
        if kind.eplan() && !part.eplan_macro.is_empty() && part.eplan_variants.is_empty() {
            problems.push(Problem::MacroMissing(file_name(&part.eplan_macro).to_string()));
        }
        PartFacts { number: part.number.clone(), description: part.description.clone(), items, problems }
    }
}

/// The result of an import, for the dialog after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub source: Source,
    /// The parts, or why the file was not imported.
    pub outcome: Result<Vec<PartFacts>, String>,
    /// How many of the parts were merged into parts already known.
    pub merged: usize,
}

/// A bug report about an import, filled in for the user (English, for the developers).
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub title: String,
    pub what: String,
    pub steps: String,
    /// Added to the technical details of the app.
    pub details: String,
}

impl Report {
    pub fn failed(source: Source, error: String) -> Report {
        Report { source, outcome: Err(error), merged: 0 }
    }

    /// Parts with something the import could not read.
    pub fn with_problems(&self) -> usize {
        self.outcome.as_ref().map_or(0, |parts| parts.iter().filter(|p| !p.problems.is_empty()).count())
    }

    /// A bug report is worth it: the import failed or left something out.
    pub fn reportable(&self) -> bool {
        self.outcome.is_err() || self.with_problems() > 0
    }

    /// The bug report about this import: what failed, how to repeat it and all the
    /// import knows about the file.
    pub fn issue(&self) -> Issue {
        let file = if self.source.name.is_empty() { "a parts file".to_string() } else { format!("`{}`", self.source.name) };
        let mut details = self.source.details.clone();
        let (title, what) = match &self.outcome {
            Err(error) => {
                let _ = writeln!(details, "- Result: failed: {error}");
                (format!("Parts import failed: {error}"), format!("Importing {file} as parts failed: {error}"))
            }
            Ok(parts) => {
                let _ = writeln!(details, "- Result: {} parts, {} merged into known parts, {} with problems", parts.len(), self.merged, self.with_problems());
                // The parts with problems first: they are what the report is about.
                let mut described: Vec<&PartFacts> = parts.iter().filter(|p| !p.problems.is_empty()).chain(parts.iter().filter(|p| p.problems.is_empty())).collect();
                described.truncate(DESCRIBED_PARTS);
                let mut first = String::new();
                with_lang(Lang::En, || {
                    for part in described {
                        let _ = writeln!(details, "\n#### Part `{}`", part.number);
                        for item in &part.items {
                            let _ = writeln!(details, "- {}", item.text());
                        }
                        for problem in &part.problems {
                            let _ = writeln!(details, "- Problem: {}", problem.text());
                            let missing = problem.missing();
                            for m in missing.iter().take(LISTED_PLACEMENTS) {
                                let _ = writeln!(details, "  - {}", m.details());
                            }
                            if missing.len() > LISTED_PLACEMENTS {
                                let _ = writeln!(details, "  - … and {} more", missing.len() - LISTED_PLACEMENTS);
                            }
                            if first.is_empty() {
                                first = problem.text();
                            }
                        }
                    }
                });
                (format!("Parts import incomplete: {first}"), format!("Importing {file} as parts left something out: {first}"))
            }
        };
        let steps = format!("1. File > Import > Import parts\n2. Choose {file} (attached to this issue, if it may be shared)");
        Issue { title, what, steps, details }
    }
}

/// The first value of the attribute `name` in `tag`.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    tag[start..].split('"').next()
}

/// What the details say about a macro file: its type, the version of EPLAN that
/// wrote it, its representations and how its 3D meshes begin.
fn macro_facts(content: &str) -> String {
    let Some(root) = content.find("<EplanPxfRoot").map(|at| &content[at..]).and_then(|rest| rest.split('>').next()) else {
        return "no EPLAN macro".into();
    };
    let mut facts = format!("{}, EPLAN {}", attribute(root, "Type").unwrap_or("?"), attribute(root, "Version").unwrap_or("?"));
    let mut representations: Vec<&str> = content.match_indices("<MacroVariant").filter_map(|(at, _)| attribute(content[at..].split('>').next()?, "MacroFuncType")).collect();
    representations.sort_unstable();
    let _ = write!(facts, ", representations {}", if representations.is_empty() { "none".to_string() } else { representations.join(" ") });
    let mut meshes: Vec<String> = content
        .match_indices("<Stream Id=\"62491\">")
        .map(|(at, found)| {
            let stream = content[at + found.len()..].trim_start();
            stream.strip_prefix("<![CDATA[").unwrap_or(stream).chars().take_while(|c| *c != '>' && *c != '<').take(24).collect()
        })
        .collect();
    meshes.sort_unstable();
    meshes.dedup();
    if !meshes.is_empty() {
        let _ = write!(facts, ", meshes `{}`", meshes.join("` `"));
    }
    facts
}

/// The files of an archive as the details list them, with its manifest.
fn archive_details(out: &mut String, files: &[(String, Vec<u8>)]) {
    let total: usize = files.iter().map(|(_, data)| data.len()).sum();
    let _ = writeln!(out, "\n#### Archive: {} files, {} bytes unpacked", files.len(), total);
    for (path, data) in files.iter().take(LISTED_FILES) {
        let _ = write!(out, "- `{path}` ({})", data.len());
        if is_macro(data) {
            let _ = write!(out, ": {}", macro_facts(&text(data)));
        }
        out.push('\n');
    }
    if files.len() > LISTED_FILES {
        let _ = writeln!(out, "- … and {} more", files.len() - LISTED_FILES);
    }
    if let Some((_, data)) = files.iter().find(|(path, _)| path.eq_ignore_ascii_case("manifest.xml")) {
        let manifest: String = text(data).chars().take(MANIFEST_CHARS).collect();
        let _ = writeln!(out, "\n#### manifest.xml\n```xml\n{}\n```", manifest.trim());
    }
}

/// What a bug report says about the file: its kind, how it begins and, of an archive,
/// its files.
fn file_details(name: &str, bytes: &[u8], kind: Kind) -> String {
    let mut out = String::from("\n### Parts import\n");
    let kind_name = with_lang(Lang::En, || kind.title());
    let _ = writeln!(out, "- File: `{}`, {} bytes, {kind_name}", if name.is_empty() { "(no name)" } else { name }, bytes.len());
    match kind {
        Kind::Edz | Kind::EdzZip => match unpack(bytes) {
            Ok(files) => archive_details(&mut out, &files),
            Err(error) => {
                let _ = writeln!(out, "- Archive: {error}");
            }
        },
        Kind::Package | Kind::Zip => match openecraft_core::zip::read_zip(bytes) {
            Ok(files) => archive_details(&mut out, &files),
            Err(error) => {
                let _ = writeln!(out, "- Archive: {error}");
            }
        },
        Kind::Unknown => {
            let start: Vec<String> = bytes.iter().take(16).map(|b| format!("{b:02X}")).collect();
            let _ = writeln!(out, "- Starts with the bytes: {}", start.join(" "));
        }
        Kind::EplanXml | Kind::Bmecat | Kind::Json | Kind::Csv => {
            let content = text(bytes);
            let start: String = content.chars().take(TEXT_CHARS).map(|c| if c.is_control() { ' ' } else { c }).collect();
            let _ = writeln!(out, "- Lines: {}\n- Starts with: `{}`", content.lines().count(), start.replace('`', "'"));
        }
    }
    out
}

#[cfg(test)]
mod tests;
