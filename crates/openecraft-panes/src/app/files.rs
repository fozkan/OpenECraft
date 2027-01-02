//! Files of the editor: saving, exports through the registry, imports of the files the
//! user opens (projects, parts, libraries, drawings, tables, …).

use super::*;
use openecraft_ui::part_editor as pe;

/// What an export or import on another thread brings back.
pub enum Done {
    /// The file name, the file type (title and extension), the content and the links of the
    /// project folder an archive lacks; `lacks`: what the export says the file lacks.
    Export { name: String, title: String, extension: String, out: Result<(Vec<u8>, Vec<openecraft_api::Changed>), String>, left_out: Vec<String>, lacks: Vec<String> },
    /// The content of an export for the folder `folder` of the vault.
    Upload { folder: String, name: String, comment: String, out: Result<Vec<u8>, String> },
    /// The project file `name` with report pages output to it, and how many.
    ReportsOutput { name: String, out: Result<(String, usize), String> },
    /// A model file read for the part it was chosen for.
    Model { name: String, model: Result<pe::Model, String> },
    /// Parts read from a parts file; `merge`: EPLAN data (EDZ, parts XML, enclosure
    /// package), merged into the parts already known; `catalog`: the scheme a BMEcat catalog was read with and its
    /// classes, without the parts.
    Parts { list: Result<Vec<parts::Part>, String>, merge: bool, source: openecraft_edz::report::Source, found: openecraft_edz::master_data::Found, catalog: Option<Box<parts::CatalogParts>> },
    /// The classes of a file, to choose those of parts from.
    Classes(Result<parts::classes::ClassTree, String>),
    /// The sheets of a floor plan for a level (its id).
    FloorPlan { level: u64, name: String, sheets: Result<Vec<openecraft_scan::Sheet>, String> },
    /// Drawing files read for reference drawings.
    RefDrawings(Vec<super::ref_drawings_ui::Reading>),
    /// What both sides of the last git merge of the folder opened touched, as `openecraft-cli check_merged` lists it.
    Merged(String),
    /// The files of the open project folder were rewritten.
    Reorganized(Result<Reorganized, String>),
    /// The files the links of the project `of` name, looked up on the disk.
    Referenced { of: ProjectKey, found: Vec<openecraft_core::collected_files::Found> },
    /// Files read to be taken into the project `of`, by the link that names each, and why others could not be read.
    Collected { of: ProjectKey, files: Vec<(String, openecraft_core::document::Document)>, failed: Vec<String> },
    /// The copy of a collected file of this name was opened, or why not.
    Opened { name: String, result: Result<(), String> },
}

/// The project a job works for: its window and its ID, as another one may be opened there meanwhile.
pub type ProjectKey = (u32, String);

/// The choice of a working section by its name: empty for the whole project. Answers the field.
pub fn section_combo(ui: &mut egui::Ui, prj: &openecraft_core::model::Project, name: &mut String) -> egui::Response {
    let title = |d: &openecraft_core::forms::ViewDef| if d.title.is_empty() { d.name.clone() } else { d.title.to_string() };
    let shown = openecraft_core::working_sections::find(prj, name).map_or_else(|_| tr("Entire project").to_string(), title);
    let combo = egui::ComboBox::from_id_salt("working_section").selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(name, String::new(), tr("Entire project"));
        for d in openecraft_core::working_sections::all(prj) {
            ui.selectable_value(name, d.name.clone(), title(d));
        }
    });
    combo.response
}

/// What a reorganisation of the project folder did.
pub struct Reorganized {
    /// The copy of the folder as it was.
    pub backup: std::path::PathBuf,
    /// Files written or removed.
    pub changed: usize,
    /// The errors and warnings of the data check of the files written.
    pub findings: usize,
    pub passed: bool,
}

/// Runs the exporter `e` on the project with its texts in `lang` (and an analysis in
/// that language).
pub fn export_in(prj: &Project, reports: Vec<openecraft_api::Report>, e: &openecraft_api::Exporter, lang: &str, args: &Map<String, serde_json::Value>) -> Result<openecraft_api::Exported, String> {
    let mut args = args.clone();
    openecraft_core::exporters::fix_section(prj, &mut args)?;
    translation::with_language(prj, e.text_language(prj, &args, lang), |prj| {
        let mut an = Analysis::build(prj);
        an.set_reports(reports);
        (e.run)(prj, &an, &Args(&args))
    })
}

/// What happens to the original of a project of an older file format that is upgraded
/// as it opens (D-R5); it picks the question.
pub enum Keep {
    /// A file or folder on this computer (its path, and the bytes of a file as they were
    /// read): the original is kept beside it first.
    Backup(String, Vec<u8>),
    /// An archive, a file of the vault or one the browser cannot write: it stays as it is.
    Stays,
    /// A file or folder the browser writes back to: saving writes over it.
    Overwrites,
}

impl Keep {
    /// The question whether to upgrade the project `name` of the file format `from`; an
    /// error when no place for the original can be found (the root of a drive).
    pub fn question(&self, name: &str, from: openecraft_core::model::FileFormat) -> Result<String, String> {
        self.question_to(name, from, FORMAT)
    }

    /// [`Keep::question`] for the file format `to`.
    pub fn question_to(&self, name: &str, from: openecraft_core::model::FileFormat, to: openecraft_core::model::FileFormat) -> Result<String, String> {
        let name = io::short_name(name);
        Ok(match self {
            Keep::Backup(path, read) => {
                let backup = openecraft_core::store::backup_path(std::path::Path::new(path), from, read)?;
                tr_fmt!("Upgrade {} from file format {} to {}? The original is kept as {}.", name, from, to, io::short_name(&backup.display().to_string()))
            }
            Keep::Stays => tr_fmt!("Upgrade {} from file format {} to {}? The original stays as it is.", name, from, to),
            Keep::Overwrites => tr_fmt!("Upgrade {} from file format {} to {}? Saving writes over the original: no backup is kept.", name, from, to),
        })
    }

    /// Keeps the original of a converted project (`Backup`): the message about the
    /// conversion (none when nothing was converted), or why the original could not be kept.
    pub fn keep(&self, conv: &openecraft_core::archive::Conversion) -> Result<Option<String>, String> {
        let Some(note) = conv.message() else { return Ok(None) };
        let Keep::Backup(path, read) = self else { return Ok(Some(note)) };
        Ok(Some(match openecraft_core::store::backup_original(std::path::Path::new(path), conv, Some(read))? {
            Some(b) => tr_fmt!("{} (original kept as {})", note, io::short_name(&b.display().to_string())),
            None => note,
        }))
    }
}

/// The extension Save suggests: a project folder (`.oecproj`, saved per operation) on the
/// desktop for a new project and for a project folder, the single file elsewhere (the web
/// editor downloads one file) and for a project opened from a file.
pub fn save_ext(file_name: Option<&str>, in_place: bool) -> &'static str {
    let folder = file_name.is_none_or(|f| openecraft_core::store::layout::is_manifest(std::path::Path::new(f)));
    if folder && in_place { openecraft_core::store::layout::EXT } else { PROJECT_EXT }
}

/// File › Copy project: the name and the scope of the copy of the open project.
#[derive(Clone, Debug, PartialEq)]
pub struct CopyProject {
    pub name: String,
    pub scope: openecraft_core::project_copy::Scope,
}

impl CopyProject {
    /// A copy of `prj`, named after it, of the whole project.
    pub fn new(prj: &Project) -> CopyProject {
        CopyProject { name: tr_fmt!("{} copy", prj.info.name), scope: Default::default() }
    }

    /// Why the copy cannot be made: it has no name. Any other name will do; its file gets
    /// `_` in place of the characters file systems refuse ([`CopyProject::file_name`]).
    pub fn problem(&self) -> Option<String> {
        self.name.trim().is_empty().then(|| tr("The project name is empty").to_string())
    }

    /// The copy of `prj` as the dialog asks for it.
    pub fn copy(&self, prj: &Project) -> Result<Project, String> {
        if let Some(problem) = self.problem() {
            return Err(problem);
        }
        let mut copy = openecraft_core::project_copy::copy(prj, self.scope);
        copy.info.name = self.name.trim().to_string();
        Ok(copy)
    }

    /// The file the copy is saved as, by the extension `ext`: named after the copy
    /// ([`openecraft_core::projects::file_name`]).
    pub fn file_name(&self, ext: &str) -> String {
        openecraft_core::projects::file_name(&self.name, ext)
    }
}
