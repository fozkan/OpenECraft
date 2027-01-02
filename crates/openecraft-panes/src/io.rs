//! Files of the editor. Dialogs, the browser file picker and downloads are
//! implemented in `openecraft_ui::io`.

pub use openecraft_ui::io::{short_name, FileSet};
use openecraft_core::archive::{self, Conversion};
use openecraft_core::model::Project;
use openecraft_core::seen_file::SeenFile;
use openecraft_core::engine::Origin;
use openecraft_core::store::history::Writer;
use openecraft_core::store::layout::{self, ProjectFolderStore};
use openecraft_core::store::{self, picked, FolderStore, MemoryStore, ProjectStore as _, Tracked};
use openecraft_core::verify;
use openecraft_i18n::{tr, tr_fmt};
use std::path::Path;
use openecraft_ui::io::{FileKind, Guard, Handle, Write};
use openecraft_core::storage::Files;
use openecraft_ui::part_editor::ModelKind;

/// What a file is opened for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Project,
    /// A project to open in a window of its own beside the open ones.
    ProjectInWindow,
    /// A project that cannot be opened, to rescue into a copy.
    Rescue,
    /// An archive to restore into a folder.
    RestoreArchive,
    /// A project dropped onto the window of a project (its number): it replaces that
    /// project, whichever is in front when it has been read.
    Dropped(u32),
    /// Import into the parts database.
    Parts,
    /// Classes to choose those of parts from (CSV, BMEcat).
    Classes,
    /// 2D / 3D model of a part.
    Model(ModelKind),
    /// Macro library (JSON) to merge.
    Macros,
    /// A project file that starts a new project (project template).
    ProjectTemplate,
    /// PLC symbol table (CSV).
    PlcTable,
    /// Symbol library (JSON) to merge into the project.
    Symbols,
    /// Title blocks (JSON) to add to the project.
    Forms,
    /// The project file of another program, opened by an importer.
    ImportProject,
    /// A file of another system, such as a device list, to import into the open project.
    ImportInto,
    /// A drawing (DXF, DWG) to import as a page.
    Drawing,
    /// The netlist of a board designed in KiCad, to add the board as a device.
    KicadBoard,
    /// A drawing (DXF, DWG) of another trade as a reference drawing.
    RefDrawing(RefTarget),
    /// A floor plan on paper (PDF, picture) to put under a level (its id).
    FloorPlan(u64),
    /// A table (CSV) changed in a spreadsheet.
    Table(openecraft_core::tables::TableKind),
    /// Translation dictionary (CSV) of the project texts.
    Dictionary,
    /// The missing words of the project texts filled in by a translator (CSV, Excel).
    MissingWords,
    /// The bill of materials with quantities edited in a spreadsheet (CSV, Excel).
    BillQuantities,
    /// Another project that gets report pages of this one.
    OutputTarget,
    /// PLC hardware configuration (AutomationML).
    Aml,
    /// A year of weather (EPW) for the daylight of the rooms.
    Weather,
    /// Device descriptions of PLC hardware (GSDML, ESI).
    DeviceDescription,
    /// Structure template (JSON) to apply to the project.
    StructureTemplate,
    /// A CNC machine with its tools (JSON) for the machining of the enclosures.
    CncMachine,
    /// A file to embed as a document page.
    Document,
    /// A bitmap to place on a page.
    Image,
    /// A DXF or DWG drawing to place on a page.
    InsertDrawing,
    /// A DXF or DWG drawing whose outline is the shape of a cutout of the panel layout (its item id).
    CutoutOutline(u64),
    /// A bitmap for the selected image element of a title block or report form.
    FormImage,
    /// The fallback image of the part picture selected in the symbol editor.
    SymbolPicture,
    /// A picture or drawing (SVG, DXF, DWG) to import into the symbol editor.
    SymbolImage,
    /// The logo of the project.
    Logo,
    /// Page templates (JSON) to add to the project.
    PageTemplates,
    /// A project to compare with.
    Compare,
    /// Change requests (CSV, JSON) of another system.
    ChangeRequests,
    /// A PDF export of the project with comments of a reviewer.
    PdfComments,
    /// Pre-planning segments and devices (CSV, Excel).
    Preplanning,
    /// Entries of the list of monitored parts (CSV, Excel): added to it, or (`true`) in its place.
    MonitoredParts(bool),
    /// Check scheme (JSON): checks switched off and message levels.
    CheckScheme,
    /// A scheme of the pane *Schemes* (#1126).
    Scheme,
    /// Settings scheme (JSON) of a project.
    SettingsScheme,
    /// Plot style table (.ctb, .stb) of AutoCAD.
    PlotStyles,
    /// Customer rule sets (JSON) to add to the project.
    RuleSets,
    /// Property library (JSON) to merge into the project.
    PropertyLibrary,
    /// Edited subproject to insert into the project.
    Subproject,
    /// A project to copy pages from.
    CopyPages,
    /// A file of an ERP, PDM, PLM, ECAD, MCAD, procurement system or wiring machine.
    Integration,
    /// Ribbon customisation (JSON) exported before.
    Ribbon,
    /// Favorites of the Insert center (JSON) exported before.
    Favorites,
    /// Saved workspaces (JSON) exported before, here or on another computer.
    Workspaces,
    /// A WASM plugin (ZIP) to load and keep.
    Plugin,
}

/// What a drawing file is read for as a reference drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefTarget {
    /// A new reference drawing under a page or a level.
    New(openecraft_core::ref_drawing::Owner),
    /// A new revision of the reference drawing with this id.
    Revision(u64),
}

impl FileKind for Purpose {
    fn writable(self) -> bool {
        self == Purpose::Project
    }

    fn start_folder(self) -> Option<String> {
        openecraft_core::settings::folder(self.default_folder()?)
    }

    fn filter(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Purpose::Project | Purpose::ProjectInWindow | Purpose::Dropped(_) => (tr("OpenECraft project or archive"), &[PROJECT_EXT, "oecz", INDEX_EXT, layout::EXT, "json"]),
            Purpose::ProjectTemplate => (tr("OpenECraft project template"), &[PROJECT_EXT, "oecz", INDEX_EXT, layout::EXT, "json"]),
            Purpose::Compare | Purpose::Subproject | Purpose::CopyPages => (tr("OpenECraft project"), &[PROJECT_EXT, INDEX_EXT, layout::EXT, "json"]),
            Purpose::RestoreArchive => (tr("OpenECraft project archive"), &[openecraft_core::archive::ARCHIVE_EXT]),
            Purpose::Rescue => (tr("OpenECraft project"), &[PROJECT_EXT, INDEX_EXT, layout::EXT, openecraft_core::archive::ARCHIVE_EXT, "json"]),
            Purpose::OutputTarget => (tr("OpenECraft project"), &[PROJECT_EXT, "json"]),
            Purpose::ChangeRequests => (tr("Change requests (CSV, JSON)"), &["csv", "json", "txt"]),
            Purpose::PdfComments => (tr("PDF with comments"), &["pdf"]),
            Purpose::Preplanning => (tr("Pre-planning (CSV, Excel)"), &["csv", "xlsx", "txt"]),
            Purpose::MonitoredParts(_) => (tr("Monitored parts (CSV, Excel)"), &["csv", "xlsx", "txt"]),
            Purpose::CheckScheme => (tr("Check scheme (JSON)"), &["json"]),
            Purpose::Scheme => (tr("Scheme (JSON)"), &["json"]),
            Purpose::SettingsScheme => (tr("Settings scheme (JSON)"), &["json"]),
            Purpose::PlotStyles => (tr("Plot style table (CTB, STB)"), &["ctb", "stb"]),
            Purpose::Parts => (tr("Parts (CSV, JSON, BMEcat, EPLAN XML, EDZ, AASX, ZIP)"), &["csv", "json", "xml", "txt", "edz", "aasx", "zip", "wspak"]),
            Purpose::Classes => (tr("Classes (CSV, BMEcat)"), &["csv", "xml", "txt"]),
            Purpose::Model(kind) => kind.filter(),
            Purpose::Macros => (tr("Macros (JSON, EMA, EDZ, DXF, DWG)"), &["json", "ema", "ems", "edz", "dxf", "dwg"]),
            Purpose::PlcTable => ("PLC symbol table (CSV)", &["csv", "txt"]),
            Purpose::Symbols => (tr("Symbol library (JSON, EMA, EDZ, KiCad, EPLAN ESL / EPJ, DXF, DWG)"), &["json", "ema", "ems", "edz", "kicad_sym", "esl", "epj", "dxf", "dwg"]),
            Purpose::Forms => (tr("Title blocks and report schemes (JSON, DXF, DWG, SVG)"), &["json", "dxf", "dwg", "svg"]),
            Purpose::StructureTemplate => (tr("OpenECraft structure template (JSON)"), &["json"]),
            Purpose::CncMachine => (tr("CNC machine (JSON)"), &["json"]),
            Purpose::PageTemplates => (tr("OpenECraft page templates (JSON)"), &["json"]),
            Purpose::RuleSets => (tr("OpenECraft rule sets (JSON)"), &["json"]),
            Purpose::PropertyLibrary => (tr("OpenECraft property library (JSON)"), &["json"]),
            Purpose::Image | Purpose::FormImage | Purpose::Logo | Purpose::SymbolPicture => (tr("Images (PNG, JPEG)"), &["png", "jpg", "jpeg"]),
            Purpose::SymbolImage => (tr("Drawings and images (DXF, DWG, SVG, PNG, JPEG)"), &["dxf", "dwg", "svg", "png", "jpg", "jpeg"]),
            Purpose::Document => (tr("Documents"), &["pdf", "docx", "doc", "xlsx", "xls", "pptx", "odt", "ods", "png", "jpg", "jpeg", "txt", "*"]),
            Purpose::Table(_) | Purpose::MissingWords => (tr("CSV or Excel"), &["csv", "txt", "xlsx"]),
            Purpose::BillQuantities => (tr("CSV or Excel"), &["csv", "xlsx"]),
            Purpose::Dictionary => ("CSV", &["csv", "txt"]),
            // The importers of plugins read further files.
            Purpose::ImportProject => (tr("Project of another program"), &["epr", "epj", "*"]),
            Purpose::ImportInto => (tr("File of another system (device list)"), &["csv", "xlsx", "json", "net", "FCStd", "fcstd", "*"]),
            Purpose::Drawing | Purpose::InsertDrawing | Purpose::RefDrawing(_) | Purpose::CutoutOutline(_) => (tr("Drawing (DXF, DWG)"), &["dxf", "dwg"]),
            Purpose::KicadBoard => (tr("KiCad netlist"), &["net"]),
            Purpose::FloorPlan(_) => (tr("Floor plan (PDF, PNG, JPEG, TIFF)"), &["pdf", "png", "jpg", "jpeg", "tif", "tiff", "gif", "webp", "bmp"]),
            Purpose::Aml => ("AutomationML", &["aml", "xml"]),
            Purpose::Weather => (tr("Weather file (EPW)"), &["epw"]),
            Purpose::Integration => (tr("Files of other systems (CSV, JSON, KiCad, FreeCAD)"), &["csv", "json", "txt", "net", "FCStd", "fcstd"]),
            Purpose::DeviceDescription => (tr("Device description (GSDML, ESI)"), &["xml"]),
            Purpose::Ribbon => (tr("Ribbon (JSON)"), &["json"]),
            Purpose::Favorites => (tr("Favorites (JSON)"), &["json"]),
            Purpose::Workspaces => (tr("Workspaces (JSON)"), &["json"]),
            Purpose::Plugin => (tr("WASM plugin (ZIP)"), &["zip"]),
        }
    }
}

impl Purpose {
    /// The default folder of the user its dialog starts in (roadmap F27B.9): projects,
    /// templates or libraries; none for the other files.
    pub fn default_folder(self) -> Option<&'static str> {
        use openecraft_core::settings::{LIBRARIES_FOLDER, PROJECTS_FOLDER, TEMPLATES_FOLDER};
        match self {
            Purpose::Project | Purpose::ProjectInWindow | Purpose::Rescue | Purpose::RestoreArchive | Purpose::Compare | Purpose::Subproject | Purpose::CopyPages | Purpose::OutputTarget => Some(PROJECTS_FOLDER),
            Purpose::ProjectTemplate | Purpose::StructureTemplate | Purpose::PageTemplates | Purpose::Forms => Some(TEMPLATES_FOLDER),
            Purpose::Parts | Purpose::Macros | Purpose::Symbols | Purpose::RuleSets | Purpose::PropertyLibrary => Some(LIBRARIES_FOLDER),
            _ => None,
        }
    }
}

/// The default folder of projects of the user (roadmap F27B.9): where Save as starts.
pub fn projects_folder() -> Option<String> {
    openecraft_core::settings::folder(openecraft_core::settings::PROJECTS_FOLDER)
}

/// Keeps the project file at `path` as `<path>.bak` before it is saved over, when the
/// user asked for a backup (`backup`, roadmap F27B.9: auto backup). Returns the backup
/// written; none without a file there (a new file, the browser).
pub fn keep_backup(path: &str, backup: bool) -> Result<Option<std::path::PathBuf>, String> {
    if !backup || !Path::new(path).is_file() {
        return Ok(None);
    }
    let to = std::path::PathBuf::from(format!("{path}.bak"));
    std::fs::copy(path, &to).map_err(|e| tr_fmt!("Cannot keep the backup {}: {}", to.display(), e))?;
    Ok(Some(to))
}

pub type FileIo = openecraft_ui::io::FileIo<Purpose>;
pub type Loaded = openecraft_ui::io::Loaded<Purpose>;

pub const PROJECT_EXT: &str = "oec";
pub use openecraft_core::storage::INDEX_EXT;

/// Gives the hidden IDs of library items (`openecraft_core::uuid`) the clock and the random
/// numbers of the platform: std has neither in the browser.
pub fn install_ids() {
    openecraft_core::uuid::set_source(openecraft_ui::io::unix_millis, openecraft_ui::io::random);
}

/// Puts the record of this computer's working copies in place
/// ([`openecraft_core::working_copy`]), made with a new computer ID the first time: on
/// the desktop the file in the local data folder the command line shares, in the browser
/// its storage. Where it cannot be kept (no folder, a browser that keeps no storage), a
/// record of this run alone, which registers no client number.
pub fn install_computer() {
    use openecraft_core::working_copy::{self, Computer, Store, FILE};
    use openecraft_ui::io::{read_setting, write_setting};
    if openecraft_ui::io::has_file_system() {
        // The key of this user on this computer for the connections of shares, beside the record.
        if let Some(dir) = openecraft_client::places::machine_data_dir("OpenECraft") {
            openecraft_core::store::share::peer::set_device_dir(dir);
        }
        if let Err(e) = working_copy::install_file(openecraft_client::places::machine_data_dir("OpenECraft").map(|d| d.join(FILE))) {
            log::error!("{e}");
        }
        return;
    }
    let stored = Computer::parse(read_setting(FILE).as_deref());
    let kept = stored.is_some();
    let computer = stored.unwrap_or_else(|| Computer::new(openecraft_ui::io::random));
    let store = (kept || write_setting(FILE, &computer.to_json()).is_ok())
        .then(|| Store { read: Box::new(|| read_setting(FILE)), write: Box::new(|c| write_setting(FILE, &c.merged(read_setting(FILE).as_deref()))) });
    working_copy::install(computer, store);
}

/// Puts the settings levels of this computer in place (`openecraft_core::settings`): the
/// files of the user, the workstation and the company the command line reads too. The
/// browser has none: there a setting comes from the project or the program default.
pub fn install_settings() {
    let notes = openecraft_client::places::install_settings();
    for note in &notes {
        log::warn!("{note}");
    }
    *SETTINGS_NOTES.lock().unwrap_or_else(|e| e.into_inner()) = notes;
}

static SETTINGS_NOTES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The notes of reading the settings files at start ([`install_settings`]), once: the
/// editor shows them as a message.
pub fn take_settings_notes() -> Vec<String> {
    std::mem::take(&mut *SETTINGS_NOTES.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Keeps a setting as the user's default for every project: the user's settings file.
pub fn set_user_setting(key: &str, value: &str) -> Result<(), String> {
    openecraft_client::places::set_setting_level(openecraft_core::settings::SettingLevel::User, key, value).map(|_| ())
}

/// `path` with the extension `ext` unless it ends in a project extension
/// ([`openecraft_core::projects::with_ext`]): the save dialogs of Linux leave out the one
/// of the filter when the user types a name without it.
pub fn with_ext(path: &str, ext: &str) -> String {
    openecraft_core::projects::with_ext(path, ext)
}

/// The path names the index file of a split project.
pub fn is_split(path: &str) -> bool {
    store::is_split_index(Path::new(path))
}

/// The project of a file the user opened: a project file or an archive
/// from its content, a split project from the folder of its index file. Only read (a
/// comparison, a template, a subproject): a project folder is peeked at, its files are not
/// remembered for a save and its open cache is not written. With what the user has to know of
/// the changes only the journal of the folder holds ([`openecraft_core::projects::peek`]).
pub fn read_project(name: &str, bytes: &[u8]) -> Result<(Project, Vec<String>), String> {
    if reads_beside(name) {
        return openecraft_core::projects::peek(Path::new(name)).map(|read| (read.project, read.notes));
    }
    open_project(name, bytes).map(|o| (o.project, Vec::new()))
}

/// A project opened to edit ([`open_project`]).
pub struct Opened {
    pub project: Project,
    pub conversion: Conversion,
    /// Read from an archive: saving writes a project file.
    pub archive: bool,
    /// The files of a split project as they were read, for saving it.
    pub tracked: Option<Tracked>,
    /// The project file as it was read, for saving it.
    pub seen: Option<SeenFile>,
    /// Files of a project folder changed since this app last wrote it (a merge, a pull).
    pub changed: Vec<String>,
    /// What the user has to know of the files: a stopped save, copies of unsaved content.
    pub notes: Vec<String>,
}

/// Like [`read_project`], for the project to edit: with the files of a split
/// project as they were read, for saving it.
pub fn open_project(name: &str, bytes: &[u8]) -> Result<Opened, String> {
    if layout::is_manifest(Path::new(name)) {
        if !openecraft_ui::io::has_file_system() {
            return Err(tr("A project folder is a folder of files: the browser cannot open it. Convert it to a project file (.oec) first.").into());
        }
        let loaded = ProjectFolderStore::open(Path::new(name))?.load()?;
        return Ok(Opened { project: loaded.project, conversion: loaded.conversion, archive: false, tracked: None, seen: None, changed: loaded.changed, notes: Vec::new() });
    }
    if !is_split(name) {
        let (project, conversion) = archive::read_project(bytes).map_err(|e| archive::with_copies(Path::new(name), e))?;
        let archive = archive::is_archive(bytes);
        let seen = (!archive && openecraft_ui::io::has_file_system()).then(|| SeenFile::of(Path::new(name), bytes));
        return Ok(Opened { project, conversion, archive, tracked: None, seen, changed: Vec::new(), notes: archive::copies_note(Path::new(name)) });
    }
    if !openecraft_ui::io::has_file_system() {
        return Err(tr("A split project is a folder of files: the browser cannot open it. Convert it to a project file (.oec) or an archive (.oecz) first.").into());
    }
    let store = FolderStore::open(Path::new(name))?;
    let store::Loaded { project, conversion, .. } = store.load()?;
    let mut tracked = store.into_seen();
    let notes = tracked.as_mut().map(openecraft_core::store::Tracked::take_notes).unwrap_or_default();
    Ok(Opened { project, conversion, archive: false, tracked, seen: None, changed: Vec::new(), notes })
}

/// The project `name` is a project folder the editor reads beside its window
/// ([`open_project`] on a job): its files, or its open cache, can take long on a slow disk
/// or share. In the browser, which has no folders, it is refused at once.
pub fn reads_beside(name: &str) -> bool {
    layout::is_manifest(Path::new(name)) && openecraft_ui::io::has_file_system()
}

/// The note for a project folder whose files changed since this app last wrote them (a
/// merge, a pull): the data check of `check_project_data` ([`verify`] without the other
/// checks) runs on them, as the command line's `open_project` (`data_check` of
/// `openecraft_api::builtin::management`); none when it finds no error.
pub fn changed_note(prj: &Project, changed: &[String]) -> Option<String> {
    if changed.is_empty() {
        return None;
    }
    let found = verify::verify_data(prj).count(openecraft_core::issue::Severity::Error);
    (found > 0).then(|| tr_fmt!("{} files of the project changed since it was last saved here (a merge?) and the project data check found {} errors: verify the project to see and repair them", changed.len(), found))
}

/// The command line that is installed beside this program, which reads git for the editor; none in the browser.
pub fn command_line() -> Option<std::path::PathBuf> {
    let program = std::env::current_exe().ok()?.with_file_name(format!("openecraft-cli{}", std::env::consts::EXE_SUFFIX));
    program.is_file().then_some(program)
}

/// What both sides of the last git merge touched in the project of the manifest or index `path`, as
/// `check_merged` of the command line `program` lists it in the language `lang`; empty when there is nothing to tell, also for a
/// folder outside git.
pub fn last_merge(program: &std::path::Path, path: &str, lang: &str) -> String {
    match last_merge_command(program, path, lang).output() {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        Ok(out) => {
            log::info!("the last merge of {path} was not checked: {}", String::from_utf8_lossy(&out.stderr).trim());
            String::new()
        }
        Err(e) => {
            log::info!("{} could not be run: {e}", program.display());
            String::new()
        }
    }
}

fn last_merge_command(program: &std::path::Path, path: &str, lang: &str) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command.args(["--lang", lang, "check_merged", "--path", path]).stdin(std::process::Stdio::null());
    // The folder may come from anyone, and git fetches a missing object of a partial clone with the program its
    // configuration names: opening a project fetches nothing. The second is for git before 2.45.
    command.env("GIT_NO_LAZY_FETCH", "1").env("GIT_ALLOW_PROTOCOL", "");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window for the program.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// The project of a folder picked in the browser: the split project of the index
/// `index` the user chose as a file (see [`picked::pick`]).
pub fn open_folder(index: &str, files: Vec<(String, Vec<u8>)>) -> Result<(Project, Conversion), String> {
    let store::Loaded { project, conversion, .. } = MemoryStore::of_files(picked::read_picked(short_name(index), files)?.1).load()?;
    Ok((project, conversion))
}

/// [`open_folder`] with the place to save it back to (`handle`: the picked folder).
pub fn open_folder_target(index: &str, files: Vec<(String, Vec<u8>)>, handle: Handle) -> Result<(Project, Conversion, WebTarget), String> {
    let (found, files) = picked::read_picked(short_name(index), files)?;
    let read = MemoryStore::of_files(files);
    let store::Loaded { project: prj, conversion: conv, .. } = read.load()?;
    let files = read.into_files();
    // Paths begin with the picked folder; writes go below it.
    let inside = found.split_once('/').map_or("", |(_, rest)| rest);
    let (dir, name) = inside.rsplit_once('/').map_or((String::new(), inside.to_string()), |(dir, name)| (format!("{dir}/"), name.to_string()));
    Ok((prj, conv, WebTarget::Folder { handle, dir, index: name, files }))
}

/// Where Save writes a project the browser opened with a [`Handle`].
pub enum WebTarget {
    /// A project file or (`archive`) an archive, of the file format `format` as it was read.
    File { handle: Handle, archive: bool, format: openecraft_core::model::FileFormat },
    /// The folder of a split project: the folder of the index below the picked one
    /// (`dir`: empty or ending in `/`), the name of the index and the files of the
    /// project as they were read or last saved.
    Folder { handle: Handle, dir: String, index: String, files: Files },
}

impl WebTarget {
    pub fn handle(&self) -> Handle {
        match self {
            WebTarget::File { handle, .. } | WebTarget::Folder { handle, .. } => *handle,
        }
    }

    /// The file format of the file or folder as it was read or last saved (a file: as it was read).
    pub fn format(&self) -> Option<openecraft_core::model::FileFormat> {
        match self {
            WebTarget::File { format, .. } => Some(*format),
            WebTarget::Folder { index, files, .. } => files.get(index).and_then(|f| openecraft_core::storage::index_format(f)),
        }
    }

    /// What saving `prj` writes (`archive`: the archive of the project) and, for a
    /// folder, its files after that.
    pub fn write(&self, prj: &Project, archive: impl FnOnce() -> Result<Vec<u8>, String>) -> Result<(Write, Option<Files>), String> {
        match self {
            WebTarget::File { archive: true, .. } => Ok((Write::File(archive()?), None)),
            WebTarget::File { .. } => Ok((Write::File(prj.checked_json()?.into_bytes()), None)),
            WebTarget::Folder { dir, index, files, .. } => {
                // A large record keeps the file of its own it has (`storage::split_in`).
                let mut new = openecraft_core::storage::split_in(prj, &|name| files.contains_key(name))?;
                // A group file whose last record went stays, empty.
                let emptied = openecraft_core::storage::emptied_groups(files.keys(), &new);
                new.extend(emptied);
                let (write, after) = folder_write(dir, index, files, new);
                Ok((write, Some(after)))
            }
        }
    }
}

/// The files to write and remove when a split project in `dir` (index `index`)
/// that holds `old` is saved as `new`, and the files of the folder after that.
///
/// The browser writes file by file, without the journal of the desktop program:
/// the index comes after the pages and records it lists, files of deleted pages
/// are removed after it. Embedded files are not removed: a page that another
/// program added may use them (the desktop program removes those left over). The
/// write is refused while the journal of a stopped save is there, and when another
/// program changed a file that it writes or removes since the project was read
/// (the guards); files others changed and the project did not are left as they are.
/// So are the files of an older layout the project did not change: written again only in
/// the form of this version, they would refuse the save for any change another program made
/// (not those of an older format, nor the pages and the index of a layout before the
/// graphics files, nor the cables and harnesses of a layout before the group files, nor the
/// parts of a layout before the part files by number: those are written whole, `picked::reformed`).
fn folder_write(dir: &str, index: &str, old: &Files, mut new: Files) -> (Write, Files) {
    use openecraft_core::storage::{graphics, EMBEDDED, INDEX};
    let path = |name: &str| if name == INDEX { format!("{dir}{index}") } else { format!("{dir}{name}") };
    // The graphics file of a page that stays stays too.
    let stay = graphics::stay(old.keys(), &new);
    new.extend(stay);
    let (writes, removes) = picked::changes(old, &new);
    let reformed = picked::reformed(old);
    let (unchanged, mut writes): (Vec<String>, Vec<String>) = writes.into_iter().partition(|name| old.contains_key(name) && reformed.get(name) == new.get(name));
    writes.sort_by_key(|name| name == INDEX);
    let removes: Vec<String> = removes.into_iter().filter(|name| !name.starts_with(EMBEDDED)).collect();
    let mut guards = vec![Guard { path: format!("{dir}{}", picked::JOURNAL), was: None }];
    // An embedded file is named by its content: any file of its name is the same.
    guards.extend(writes.iter().chain(&removes).filter(|name| !name.starts_with(EMBEDDED)).map(|name| Guard { path: path(name), was: old.get(name).cloned() }));
    // The index names the format: nothing is written beside one another program rewrote
    // (a newer version's, D-R5), as on the desktop.
    if !writes.iter().any(|name| name == INDEX) {
        guards.push(Guard { path: path(INDEX), was: old.get(INDEX).cloned() });
    }
    let write = Write::Folder { writes: writes.iter().map(|name| (path(name), new[name].clone())).collect(), removes: removes.iter().map(|name| path(name)).collect(), guards };
    let mut after = new;
    for name in unchanged {
        after.insert(name.clone(), old[&name].clone());
    }
    for (name, content) in old {
        if name.starts_with(EMBEDDED) && !after.contains_key(name) {
            after.insert(name.clone(), content.clone());
        }
    }
    (write, after)
}

/// The message of a write back to a folder that another program changed.
pub fn folder_changed(dir: &str, changed: &[String]) -> String {
    if changed.iter().any(|path| path.strip_prefix(dir) == Some(picked::JOURNAL)) {
        return picked::save_stopped();
    }
    let names: Vec<&str> = changed.iter().map(|path| path.strip_prefix(dir).unwrap_or(path)).collect();
    picked::changed_by_both(&names)
}

/// The files of a picked folder to read for the split project of `index`; all index
/// files when there is none to pick, so that opening says why.
pub fn folder_files(index: &str, paths: &[String]) -> Vec<usize> {
    match picked::pick(short_name(index), paths) {
        Ok(picked) => picked.into_iter().map(|(at, _)| at).collect(),
        Err(_) => (0..paths.len()).filter(|&at| is_split(&paths[at])).collect(),
    }
}

/// What came of [`write_project`].
#[derive(Debug, Default, PartialEq)]
pub struct Saved {
    /// The files of the folder another program changed meanwhile, which were kept.
    pub foreign: usize,
    /// What the user has to know: where another program's version of the file is kept.
    pub note: Option<String>,
}

/// Writes the project to `path`: a project file, or for an index file the changes
/// to the folder of a split project (`tracked`: its files as the project was read,
/// see [`FolderStore::save_to`]). Returns the number of files of the folder another
/// program changed meanwhile: they were kept and are not in `prj`. A project folder saved
/// over gives its library revisions to `writer` (`store::history`), as a `save`. A project file another program changed
/// since `seen` is written over only with `overwrite` ([`openecraft_core::seen_file::write`]).
pub fn write_project(path: &str, prj: &Project, tracked: &mut Option<Tracked>, seen: &mut Option<SeenFile>, overwrite: bool, writer: Option<&mut Writer>) -> Result<Saved, String> {
    write_project_at(path, prj, tracked, seen, overwrite, writer, None)
}

/// [`write_project`]; `replaces`: another project is there, which is written over once this last look allows it
/// ([`ProjectFolderStore::replace_at`]; a file is looked at before its new content is written beside it).
pub fn write_project_at(path: &str, prj: &Project, tracked: &mut Option<Tracked>, seen: &mut Option<SeenFile>, overwrite: bool, writer: Option<&mut Writer>, replaces: Option<layout::LastLook>) -> Result<Saved, String> {
    if layout::is_manifest(Path::new(path)) {
        let file = Path::new(path);
        let mut writer = writer;
        // Save and Save as are the user's: named `editor` whatever the last step was (the lines
        // of the steps are written by their commits, with their own front end).
        if let Some(w) = writer.as_deref_mut() {
            w.set_origin(Origin::Editor);
            w.command = "save".into();
        }
        // A manifest that is not there yet makes a project folder.
        let saved = match replaces {
            Some(look) => ProjectFolderStore::replace_at(file, prj, writer, look)?,
            None => ProjectFolderStore::save_to(file, prj, writer)?,
        };
        Ok(Saved { foreign: saved.foreign, note: None })
    } else {
        write_file(path, prj, tracked, seen, overwrite, || replaces.map_or(Ok(()), |look| look()))
    }
}

/// [`write_project`] for a file, a single one or the index of a split project, on any thread; `before` runs once the file
/// may be written and before it is.
pub fn write_file(path: &str, prj: &Project, tracked: &mut Option<Tracked>, seen: &mut Option<SeenFile>, overwrite: bool, before: impl FnOnce() -> Result<(), String>) -> Result<Saved, String> {
    if is_split(path) {
        before()?;
        return FolderStore::save_to(Path::new(path), prj, tracked).map(|saved| Saved { foreign: saved.foreign, note: None });
    }
    let backup = || before().and_then(|()| keep_backup(path, openecraft_core::settings::auto_backup()).map(|_| ()));
    let written = openecraft_core::seen_file::write(Path::new(path), prj.checked_json()?.as_bytes(), seen.as_ref(), overwrite, backup)?;
    let note = written.note();
    *seen = Some(written.seen);
    Ok(Saved { foreign: 0, note })
}

#[cfg(test)]
mod tests;
