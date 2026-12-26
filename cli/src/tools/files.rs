//! File tools: the files of a project folder or split project read as files (plan 3.25,
//! PR 7), for people and agents who edit them by hand. `fmt` writes them in the canonical
//! form, `check_files` names the problems of the files with their lines, `show_file` names
//! the ids of a file, `find_device` finds the records of a tag.

use super::{optional, param, Args, Kind, Tool};
use crate::mcp::resolve;
use crate::session::Session;
use openecraft_core::fsys::{self, FileSystem};
use openecraft_core::model::device_ref::key_id;
use openecraft_core::model::names::{Kind as NameKind, Texts};
use openecraft_core::model::Project;
use openecraft_core::sample;
use openecraft_core::storage::{self, file_check, library, merge, schema};
use openecraft_core::store::cache::DIR as CACHE;
use openecraft_core::store::{is_split_index, layout, repair, split_files, split_stopped_save, FolderStore, ProjectFolderStore, ProjectStore};
use openecraft_core::structure::Dt;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

const PROJECT: &str = tr_const!("Project folder, its .oecproj file or the index of a split project (.oecp)");

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "fmt",
        help: tr_const!("Writes the files of a project folder or split project in the form the editor writes them, without changing what they hold: one property per line and, in the files the merge driver reads by their type (pages, devices, cables, ...), the keys in the writer's order and the values at their default left out. For files edited by hand or by an agent"),
        params: &[
            optional("path", Kind::Str, tr_const!("Project folder, its .oecproj file or the index of a split project (.oecp): all its files")),
            optional("files", Kind::Str, tr_const!("Files of a project folder or split project, separated by ';'")),
            optional("check", Kind::Bool, tr_const!("Writes nothing: lists the files that are not in the canonical form and fails if there are any")),
        ],
        needs_project: false,
        run: fmt,
    },
    Tool {
        name: "check_files",
        help: tr_const!("Checks the files of a project folder or split project and names each problem with its file and line: files that do not parse or hold both sides of a merge conflict of git, IDs that are malformed or used twice, keys written more than once, references to objects the files do not have, IDs of a client number without its file in data/clients/, records in another file than the one their key or ID names and values the schema of their kind of file does not allow (skill/schemas/). Fails if there are any, with the findings as JSON on the last line"),
        params: &[param("path", Kind::Str, PROJECT)],
        needs_project: false,
        run: check_files,
    },
    Tool {
        name: "repair_project",
        help: tr_const!("Repairs a project folder that does not open because files of it are damaged or hold both sides of a merge conflict of git: each such file is taken from the daily backup in the folder (backup.oecz) with the changes of the history made after it, every other file stays. Shows what it would do; with apply it copies the damaged files beside the folder (<folder>.damaged-<date>.bak) and writes the repaired ones. Files that could not be recovered are listed as lost"),
        params: &[
            param("path", Kind::Str, tr_const!("Project folder or its .oecproj file")),
            optional("apply", Kind::Bool, tr_const!("Repairs the folder (default: only shows what a repair would do)")),
        ],
        needs_project: false,
        run: repair_project,
    },
    Tool {
        name: "show_file",
        help: tr_const!("Shows a file of a project folder or split project with the name of every object ID after it (device and cable tag, page name, wire number, structure identifier)"),
        params: &[param("path", Kind::Str, tr_const!("File of a project folder or split project"))],
        needs_project: false,
        run: show_file,
    },
    Tool {
        name: "find_device",
        help: tr_const!("Finds the files and lines of a device: a full tag such as =PLANT+CAB1-K1, or a tag without structure such as -K1 for every device of that name"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag")), param("path", Kind::Str, PROJECT)],
        needs_project: false,
        run: find_device,
    },
    Tool {
        name: "fold_journal",
        help: tr_const!("For the pre-commit hook of git: asks the program that has the project folder open (the editor or an MCP server) to write the changes of its operation journal into the files now, and fails while changes of the journal are not in the files (no program answered, or one that ended left them), so that the commit is refused"),
        params: &[optional("path", Kind::Str, tr_const!("Project folder or its .oecproj file; the current folder when left out"))],
        needs_project: false,
        run: fold_journal,
    },
    Tool {
        name: "file_schemas",
        help: tr_const!("Writes a JSON Schema (draft 2020-12) for each kind of file of a project folder or split project into a folder, <kind>.schema.json: the frame of the file with the records learnt from the demo and every example project, the property values with the built-in definitions. The agent skill set holds them in skill/schemas/. With project instead of path, the schemas of that project with its own property definitions too, in its .cache/schemas/, and a .vscode/settings.json that gives each file its schema if the folder has none"),
        params: &[
            optional("path", Kind::Str, tr_const!("Folder to write the schemas into")),
            optional("project", Kind::Str, tr_const!("Project folder, its .oecproj file or the index of a split project (.oecp): its schemas into its .cache/schemas/")),
        ],
        needs_project: false,
        run: file_schemas,
    },
    Tool {
        name: "share_requests",
        help: tr_const!("Lists the computers that ask to join the project folder this MCP server hosts, or on the command line the folder of --project that another program of yours hosts (an MCP server without a window), with the code each shows on its screen: answer with share_approve or share_deny. The names are what the other computer claims, not checked. host_key is the key of this computer, for a guest that is warned of it. An editor is asked for each time a program joins to edit, a reader once per project; programs of the same user on this computer are never asked"),
        params: &[],
        needs_project: false,
        run: share_requests,
    },
    Tool {
        name: "share_approve",
        help: tr_const!("Lets in the computer whose request to join shows the code (share_requests). An AI agent asks its user first, each time; it is refused unless the setting OPENECRAFT_AGENTS_APPROVE_JOINS=true lets agents approve: the user then approves in a terminal, with this command and --project"),
        params: &[param("code", Kind::Str, JOIN_CODE)],
        needs_project: false,
        run: share_approve,
    },
    Tool {
        name: "share_deny",
        help: tr_const!("Keeps out the computer whose request to join shows the code (share_requests); it may ask again after a minute"),
        params: &[param("code", Kind::Str, JOIN_CODE)],
        needs_project: false,
        run: share_deny,
    },
    Tool {
        name: "share_confirm_host",
        help: tr_const!("Confirms the host of a project folder on a share whose key differs from the one met before, by the key its error showed: ask your user to compare it with the key the host's program shows first (host_key of share_requests, the window Known computers). Refused unless the setting OPENECRAFT_AGENTS_CONFIRM_HOST=true lets agents confirm"),
        params: &[param("key", Kind::Str, tr_const!("The device key of the host, 64 hexadecimal digits"))],
        needs_project: false,
        run: share_confirm_host,
    },
];

const JOIN_CODE: &str = tr_const!("The code of the request, such as 123 456");

/// The requests to join the folder this run hosts ([`Session::join_requests`]).
fn share_requests(s: &mut Session, _: &Args) -> Result<Value, String> {
    use openecraft_core::store::share::peer::{Recognition, Role};
    let requests: Vec<Value> = s
        .join_requests()?
        .into_iter()
        .map(|r| {
            let met = match &r.recognition {
                Recognition::Known { .. } => "known",
                Recognition::Renamed { .. } => "renamed",
                Recognition::NewComputer => "new_computer",
                Recognition::DoubleCheck { .. } => "double_check",
                Recognition::New => "new",
                Recognition::Unread => "unreadable",
            };
            let met_as = match &r.recognition {
                Recognition::Renamed { was: name } | Recognition::DoubleCheck { like: name } => Some(name),
                _ => None,
            };
            json!({"code": r.code, "claimed_user": r.peer.user, "claimed_computer": r.peer.computer, "key": r.peer.key, "role": if r.role == Role::Editor { "editor" } else { "reader" }, "met": met, "met_as": met_as})
        })
        .collect();
    let host_key = openecraft_core::store::share::peer::device().map(|device| device.public()).unwrap_or_default();
    let mut answer = json!({ "requests": requests, "host_key": host_key });
    if let Some(why) = openecraft_core::store::share::peer::device_problem() {
        answer["host_key_problem"] = tr_fmt!("The key of this computer cannot be kept, so it is another one in each run: {}", why).into();
    }
    Ok(answer)
}

fn share_approve(s: &mut Session, a: &Args) -> Result<Value, String> {
    let agent = s.origin == openecraft_core::engine::Origin::Mcp;
    if agent && !is_on(std::env::var("OPENECRAFT_AGENTS_APPROVE_JOINS").ok().as_deref()) {
        return Err(tr("AI agents may not let a computer in. Ask your user to do it in a terminal (openecraft-cli share_approve with --project and --code), or to turn on the setting OPENECRAFT_AGENTS_APPROVE_JOINS=true.").to_string());
    }
    answer_join(s, a, true)
}

fn share_deny(s: &mut Session, a: &Args) -> Result<Value, String> {
    answer_join(s, a, false)
}

fn answer_join(s: &mut Session, a: &Args, approve: bool) -> Result<Value, String> {
    let code = a.str("code").unwrap_or_default().trim();
    if !s.answer_join(code, approve)? {
        return Err(tr_fmt!("No computer waits with the code {}", code));
    }
    Ok(json!({ "code": code, "approved": approve }))
}

/// Confirms the host of the device key for this run ([`openecraft_core::store::share::peer::confirm_host_key`]),
/// when the setting `OPENECRAFT_AGENTS_CONFIRM_HOST` lets agents do it.
fn share_confirm_host(_: &mut Session, a: &Args) -> Result<Value, String> {
    let allowed = is_on(std::env::var("OPENECRAFT_AGENTS_CONFIRM_HOST").ok().as_deref());
    confirm_host_by_agent(a.str("key").unwrap_or_default(), allowed)
}

/// Whether the value of a setting that lets agents do what their user should decide is on: off unless set.
fn is_on(value: Option<&str>) -> bool {
    matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("true" | "1" | "yes"))
}

fn confirm_host_by_agent(key: &str, allowed: bool) -> Result<Value, String> {
    if !allowed {
        return Err(tr("AI agents may not confirm a host whose key differs from the one met before. Ask your user to confirm it with --confirm-host or OPENECRAFT_CONFIRM_HOST, or to turn on the setting OPENECRAFT_AGENTS_CONFIRM_HOST=true.").to_string());
    }
    if !openecraft_core::store::share::peer::confirm_host_key(key) {
        return Err(tr_fmt!("{} is not the key of a host: 64 hexadecimal digits, as the host's program shows it", key));
    }
    Ok(json!({ "key": key, "confirmed": true }))
}

/// Folds the journal of a project folder before a commit of git ([`openecraft_core::store::local::fold_before_commit`]).
fn fold_journal(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = Path::new(a.str("path").unwrap_or("."));
    // A split project has no journal: nothing waits.
    let on = OnDisk::named(path)?;
    // The folder this MCP server hosts: it folds itself, it cannot answer its own request.
    if let Some(folded) = s.fold_hosted(&on.dir) {
        return Ok(json!({ "folded": folded? }));
    }
    let seq = openecraft_core::store::local::fold_before_commit(&fsys::Native, &on.dir)?;
    Ok(json!({ "folded": seq }))
}

/// Keys whose numbers are object ids.
const ID_KEYS: &[&str] = &["id", "ids", "section", "parent", "structure", "page", "pages", "wire", "wires", "object", "device", "cable", "harness", "enclosure", "Mounting", "mounted_on", "item", "items", "node", "nodes"];

/// A project on disk: its folder and the file that opens it (the manifest of a project
/// folder or the index of a split project).
#[derive(Clone)]
pub(super) struct OnDisk {
    pub(super) dir: PathBuf,
    pub(super) opener: PathBuf,
    /// Name of the index in the folder.
    index: String,
}

impl OnDisk {
    /// The project of a folder, a manifest or an index (an absolute path).
    fn at(path: &Path) -> Option<OnDisk> {
        if path.is_dir() {
            let entries: Vec<PathBuf> = std::fs::read_dir(path).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
            let found = entries.iter().find(|p| layout::is_manifest(p)).or_else(|| entries.iter().find(|p| is_split_index(p)))?;
            return OnDisk::at(found);
        }
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        if layout::is_manifest(path) {
            return Some(OnDisk { dir, opener: path.to_path_buf(), index: "project.json".into() });
        }
        let index = path.file_name()?.to_string_lossy().into_owned();
        is_split_index(path).then(|| OnDisk { dir, opener: path.to_path_buf(), index })
    }

    /// The project a file (an absolute path) lies in, not above `root`.
    fn of_file(file: &Path, root: Option<&Path>) -> Option<OnDisk> {
        let root = root.map(resolve);
        file.ancestors().skip(1).take_while(|dir| root.as_ref().is_none_or(|root| dir.starts_with(root))).find_map(OnDisk::at)
    }

    pub(super) fn named(path: &Path) -> Result<OnDisk, String> {
        OnDisk::at(&resolve(path)).ok_or_else(|| tr_fmt!("{} is no project folder or split project", path.display()))
    }

    /// The project of the parameter `path`, else the open one; the command line then takes the current folder, as git does.
    pub(super) fn asked(s: &Session, a: &Args) -> Result<OnDisk, String> {
        let path = match a.str("path").map(str::trim).filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| s.path.clone()) {
            Some(path) => path,
            None if s.origin == openecraft_core::engine::Origin::Mcp => return Err(tr("Name the folder: no project folder is open").into()),
            None => std::env::current_dir().map_err(|e| openecraft_i18n::io_error(&e))?,
        };
        OnDisk::named(&path)
    }

    /// Path of a file in the project, `/` separated, as the merge driver names it.
    fn name_of(&self, file: &Path) -> String {
        let rel = file.strip_prefix(&self.dir).unwrap_or(file);
        rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
    }

    /// Whether a file (an absolute path, links resolved) is one of [`OnDisk::files`].
    fn holds(&self, file: &Path) -> bool {
        if !file.starts_with(&self.dir) {
            return false;
        }
        let name = self.name_of(file);
        let hidden = name.split('/').any(|part| part.starts_with('.'));
        name == self.index || !hidden && file_check::checked(&name)
    }

    /// The JSON files of the project: the index, the pages, the data, the library and the lists of
    /// the snapshots of a folder.
    fn files(&self) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = [self.dir.join(&self.index)].into_iter().filter(|p| p.is_file()).collect();
        let mut dirs = vec![self.dir.join("pages"), self.dir.join("data"), self.dir.join(library::DIR), self.dir.join(storage::snapshots::DIR)];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                // Not through a link: it may lead out of the project.
                let Ok(kind) = entry.file_type() else { continue };
                let path = entry.path();
                if kind.is_dir() && !path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) {
                    dirs.push(path);
                } else if kind.is_file() && self.holds(&path) {
                    files.push(path);
                }
            }
        }
        files.sort();
        files
    }

    /// The project, read without taking part in the saves of a session that has it open.
    fn open(&self) -> Result<Project, String> {
        if layout::is_manifest(&self.opener) {
            Ok(ProjectFolderStore::open(&self.opener)?.peek()?.project)
        } else {
            Ok(FolderStore::open(&self.opener)?.load()?.project)
        }
    }

    /// Whether the files are in the form of this version (an error for a newer one).
    fn is_current(&self) -> Result<bool, String> {
        let index = storage::is_current(&read(&self.dir.join(&self.index))?)?;
        Ok(index && (!layout::is_manifest(&self.opener) || ProjectFolderStore::open(&self.opener)?.is_current()))
    }

    /// The files are in the form of this version: `fmt` neither writes a project of a newer
    /// version by the rules of this one nor upgrades half of an older one.
    fn check_current(&self) -> Result<(), String> {
        if self.is_current()? {
            return Ok(());
        }
        Err(tr_fmt!("{} was written by an older version: open it with the editor or the command line and save it once, then run fmt", fsys::display_path(&self.opener)))
    }
}

/// The project of a file of a project folder or split project and the file (absolute, links
/// resolved); with an MCP root only a project in it.
fn project_file(file: &Path, root: Option<&Path>) -> Result<(OnDisk, PathBuf), String> {
    let full = resolve(file);
    let on = OnDisk::of_file(&full, root).filter(|on| on.holds(&full));
    on.map(|on| (on, full)).ok_or_else(|| tr_fmt!("{} is no file of a project folder or split project", file.display()))
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", fsys::display_path(path), openecraft_i18n::io_error(&e)))
}

fn fmt(s: &mut Session, a: &Args) -> Result<Value, String> {
    let mut files: Vec<(OnDisk, PathBuf)> = Vec::new();
    if let Some(path) = a.str("path") {
        let on = OnDisk::named(Path::new(path))?;
        files.extend(on.files().into_iter().map(|file| (on.clone(), file)));
    }
    for file in a.str("files").unwrap_or_default().split(';').map(str::trim).filter(|f| !f.is_empty()) {
        files.push(project_file(Path::new(file), s.mcp_root.as_deref())?);
    }
    if a.str("path").is_none() && files.is_empty() {
        return Err(tr("Give the project (path) or its files (files)").to_string());
    }
    // A file named by `path` and `files`, or twice: once (both give resolved paths).
    let mut given = BTreeSet::new();
    files.retain(|(_, file)| given.insert(file.clone()));
    let mut checked = BTreeSet::new();
    for (on, _) in &files {
        if checked.insert(on.dir.clone()) {
            // The folder this MCP server hosts: its journal first, or the files written turn into another program's.
            s.files_current(&on.dir)?;
            on.check_current()?;
        }
    }
    // Every file is read before one is written: a file that cannot be read writes none.
    let (mut changed, mut untyped) = (Vec::new(), Vec::new());
    for (on, file) in &files {
        let bytes = read(file)?;
        let name = on.name_of(file);
        let canonical = merge::canonical_file(&name, &bytes)?;
        if canonical.untyped {
            untyped.push(name);
        } else if canonical.content != bytes {
            changed.push((name, file, canonical.content));
        }
    }
    let names: Vec<&str> = changed.iter().map(|(name, _, _)| name.as_str()).collect();
    if a.flag("check") {
        if !untyped.is_empty() {
            return Err(tr_fmt!("Files that do not read as their type ({}): {}", untyped.len(), untyped.join(", ")));
        }
        if !names.is_empty() {
            return Err(tr_fmt!("Not in the canonical form ({}): {}", names.len(), names.join(", ")));
        }
        return Ok(json!({ "files": files.len(), "not_canonical": [] }));
    }
    for (_, file, content) in &changed {
        fsys::Native.write_atomic(file, content).map_err(|e| tr_fmt!("Cannot write {}: {}", fsys::display_path(file), openecraft_i18n::io_error(&e)))?;
    }
    Ok(json!({ "files": files.len(), "changed": names, "not_typed": untyped }))
}

/// Checks the files of a project as `storage::file_check` does, each problem with its file and
/// line: the lines as text, then the findings as JSON on the last line.
fn check_files(s: &mut Session, a: &Args) -> Result<Value, String> {
    let on = OnDisk::named(Path::new(a.req("path")))?;
    s.files_current(&on.dir)?;
    // The files the reader of the project reads, links and hidden files included.
    let manifest = if layout::is_manifest(&on.opener) { Some(read(&on.opener)?) } else { None };
    let files = if manifest.is_some() { layout::files_of(&on.opener)? } else { split_files(&on.opener)? };
    // The manifest and the index first: one that does not parse is named with its line, before
    // the check of the version reads them.
    let manifest_read = manifest.clone();
    let mut found: Vec<file_check::Finding> = manifest.and_then(|bytes| file_check::parse_problem(&on.name_of(&on.opener), &bytes)).into_iter().collect();
    let heads = found.is_empty() && files.get(storage::INDEX).is_none_or(|index| file_check::parse_problem(storage::INDEX, index).is_none());
    // Of a layout not known or older (its files are named and grouped otherwise): only the files
    // that do not parse.
    let parse_only = |files: &storage::Files| file_check::check(files, || None).into_iter().filter(|f| f.problem == file_check::Problem::Parse);
    if heads && on.is_current()? {
        // Opened from the files read, never through the store: opening a split project finishes a
        // save that was stopped, which writes into the folder.
        let opened = if manifest_read.is_none() { storage::join(&files).map(|(prj, _)| prj) } else { on.open() };
        // Every file against the frame of its kind and the property values against their
        // definitions, the project's own too.
        let none = Project::default();
        let defs = opened.as_ref().unwrap_or(&none);
        found.extend(file_check::schema_findings(&files, &schema::values([], defs)?));
        // The records only when the project does not open: their schemas are learnt from samples,
        // which do not show every form the reader takes. Nor a file that reads as its model type.
        if opened.is_err() {
            let kinds = schema::values(sample_files()?.iter().map(|(name, content)| (name.as_str(), content.as_slice())), defs)?;
            let named: BTreeSet<String> = found.iter().map(|f| f.file.clone()).collect();
            let mut read: HashMap<String, bool> = HashMap::new();
            for finding in file_check::schema_findings(&files, &kinds) {
                let taken = named.contains(&finding.file) || *read.entry(finding.file.clone()).or_insert_with(|| files.get(&finding.file).is_some_and(|content| merge::reads(&finding.file, content)));
                if !taken {
                    found.push(finding);
                }
            }
        }
        found.extend(file_check::check(&files, || Some(opened)));
        found.sort();
    } else {
        found.extend(parse_only(&files));
        found.sort();
        if heads && found.is_empty() {
            return Err(tr_fmt!("{} was written by an older version: open it with the editor or the command line and save it once, then check its files", fsys::display_path(&on.opener)));
        }
    }
    // A save that was stopped: the files are checked as they are, before the next open finishes it.
    if let Some(journal) = split_stopped_save(&on.opener).filter(|_| manifest_read.is_none()) {
        found.insert(0, file_check::Finding { file: journal.to_string(), line: 1, problem: file_check::Problem::Parse, message: tr("A save of the project was stopped: the next open finishes it, check the files after that").to_string() });
    }
    // The JSON files the check reads (the embedded files are read only to open the project).
    let checked = files.keys().filter(|name| file_check::checked(name)).count();
    if found.is_empty() {
        return Ok(json!({ "files": checked, "findings": [] }));
    }
    let shown = |file: &str| if file == storage::INDEX { on.index.clone() } else { file_check::one_line(file) };
    let lines: Vec<String> = found.iter().map(|f| format!("{}:{}: {} ({})", shown(&f.file), f.line, f.message, f.problem.name())).collect();
    // The JSON keeps the names as they are; the lines of text escape their control characters.
    let named = |file: &str| if file == storage::INDEX { on.index.clone() } else { file.to_string() };
    let records: Vec<Value> = found.iter().map(|f| json!({ "file": named(&f.file), "line": f.line, "problem": f.problem.name(), "message": f.message })).collect();
    let text = tr_fmt!("Problems in the files of the project ({}):\n{}", found.len(), lines.join("\n"));
    // The line and paragraph separators escaped too, which serde_json writes as they are: the JSON
    // stays the last line for a reader that splits at them.
    let json = json!({ "files": checked, "findings": records }).to_string().replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029");
    Err(format!("{text}\n{json}"))
}

/// Plans the repair of a project folder from its backup and history (`store::repair`), and with
/// `apply` makes it.
fn repair_project(s: &mut Session, a: &Args) -> Result<Value, String> {
    let on = OnDisk::named(Path::new(a.req("path")))?;
    if !layout::is_manifest(&on.opener) {
        return Err(tr_fmt!("{} is no project folder (.oecproj)", fsys::display_path(&on.opener)));
    }
    // The damaged files are kept beside the folder: an MCP server confined to a folder keeps them inside.
    if let Some(root) = s.mcp_root.as_deref() {
        let beside = on.dir.parent().map(Path::to_path_buf).unwrap_or_default();
        if !beside.starts_with(resolve(root)) {
            return Err(format!("{} is outside {}, the folder this MCP server may use (OPENECRAFT_MCP_ROOT)", beside.display(), root.display()));
        }
    }
    let open = s.path.clone().filter(|p| a.flag("apply") && crate::session::same_file(p, &on.opener));
    if open.is_some() && s.unsaved() {
        return Err(tr("Save the open project first").into());
    }
    let plan = repair::plan(&on.opener)?;
    let mut out = json!({ "path": fsys::display_path(&on.opener), "backup": plan.backup, "files": plan.files, "notes": plan.notes, "applied": a.flag("apply") });
    if a.flag("apply") {
        out["kept"] = json!(fsys::display_path(&plan.apply()?));
    }
    // The open project is read again from the files as they are now.
    if let Some(path) = open {
        s.open(&path.display().to_string())?;
    }
    Ok(out)
}

/// The name of every object of the project by its id.
pub(super) fn names(prj: &Project) -> HashMap<u64, String> {
    let mut names = HashMap::new();
    let numbers = openecraft_core::wirenum::wire_numbers(prj, &openecraft_core::netlist::Netlist::build(prj, false), None);
    for pg in &prj.pages {
        let page = tr_fmt!("page {}", pg.name);
        for id in openecraft_core::options::item_ids(pg) {
            names.insert(id, tr_fmt!("on page {}", pg.name));
        }
        for s in &pg.symbols {
            let name = if s.tag.is_empty() { &s.sym } else { &s.tag };
            names.insert(s.id, tr_fmt!("{} on page {}", name, pg.name));
        }
        for (w, number) in pg.wires.iter().filter_map(|w| Some((w, numbers.get(&w.id)?))) {
            names.insert(w.id, tr_fmt!("wire {} on page {}", number, pg.name));
        }
        names.insert(pg.id, page);
    }
    for s in &prj.sections {
        names.insert(s.id, tr_fmt!("section {}", s.number));
    }
    for s in prj.structures.segments.iter().filter(|s| s.id != 0) {
        names.insert(s.id, s.aspect.format(&s.identifier));
    }
    let texts = Texts::of(&prj.structures);
    for row in prj.names() {
        names.insert(row.id, row.tag(&texts));
    }
    names
}

/// The keys of a line, each with the text after its colon.
fn pairs(line: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let Some(end) = string_end(after) else { break };
        rest = &after[end + 1..];
        if let Some(value) = rest.trim_start().strip_prefix(':') {
            found.push((&after[..end], value.trim_start()));
        }
    }
    found
}

/// The whole numbers a value starts with, alone or in a list (also written as floats, as the
/// readers take them).
fn numbers(value: &str) -> Vec<u64> {
    let (list, numbers) = match value.strip_prefix('[') {
        Some(inner) => (true, &inner[..inner.find(']').unwrap_or(inner.len())]),
        None => (false, &value[..value.find([',', '}', ']', ' ']).unwrap_or(value.len())]),
    };
    let whole = |n: &str| n.parse::<u64>().ok().or_else(|| n.parse::<f64>().ok().filter(|f| f.fract() == 0.0 && (0.0..u64::MAX as f64).contains(f)).map(|f| f as u64));
    let parsed: Option<Vec<u64>> = numbers.split(',').map(str::trim).filter(|n| !(list && n.is_empty())).map(whole).collect();
    parsed.unwrap_or_default()
}

/// The object ids a line names: the whole numbers after one of [`ID_KEYS`].
fn ids_of(line: &str) -> Vec<u64> {
    pairs(line).into_iter().flat_map(|(key, value)| key_ids(key).into_iter().chain(if ID_KEYS.contains(&key) { numbers(value) } else { Vec::new() })).collect()
}

/// The ids a key of a map by device or route names (`~17`, `~17:A1|~23:B2`, `hose:~17:A1|…`, layout 9).
fn key_ids(key: &str) -> Vec<u64> {
    key.split('|').filter_map(|end| key_id(end.strip_prefix("hose:").unwrap_or(end)).map(|(id, _)| id)).collect()
}

/// Where the JSON string that `text` starts in ends (at its closing quote).
fn string_end(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return Some(i),
            _ => escaped = false,
        }
    }
    None
}

/// The line with the names of the ids it holds after it.
fn named_line(line: &str, names: &HashMap<u64, String>) -> String {
    let found: Vec<&str> = ids_of(line).iter().filter_map(|id| names.get(id)).map(String::as_str).collect();
    if found.is_empty() {
        line.to_string()
    } else {
        format!("{line}  // {}", found.join(", "))
    }
}

fn show_file(s: &mut Session, a: &Args) -> Result<Value, String> {
    let (on, file) = project_file(Path::new(a.req("path")), s.mcp_root.as_deref())?;
    // The folder this MCP server hosts shows the steps of its journal.
    s.files_current(&on.dir)?;
    let text = String::from_utf8_lossy(&read(&file)?).into_owned();
    let names = names(&on.open()?);
    let lines: Vec<String> = text.lines().map(|line| named_line(line, &names)).collect();
    Ok(Value::String(lines.join("\n")))
}

/// The record that starts or holds line `at`: the lines from the object it is in to its end
/// (the files hold one property per line, two spaces deeper per level).
fn record(lines: &[&str], at: usize) -> std::ops::Range<usize> {
    let depth = |line: &str| line.len() - line.trim_start().len();
    let opens = |line: &str| line.trim_end().ends_with('{');
    let start = if opens(lines[at]) { Some(at) } else { (0..at).rev().find(|&i| depth(lines[i]) < depth(lines[at]) && opens(lines[i])) };
    let Some(start) = start else { return at..at + 1 };
    let end = (start + 1..lines.len()).find(|&i| depth(lines[i]) == depth(lines[start])).unwrap_or(lines.len() - 1);
    start..end + 1
}

fn find_device(s: &mut Session, a: &Args) -> Result<Value, String> {
    let tag = a.req("tag").trim();
    if tag.is_empty() {
        return Err(tr("Give a device tag").to_string());
    }
    let on = OnDisk::named(Path::new(a.req("path")))?;
    s.files_current(&on.dir)?;
    let prj = on.open()?;
    let texts = Texts::of(&prj.structures);
    // The tags as they are kept, matched without the spaces around them.
    let devices: Vec<(String, u64)> = prj
        .names()
        .iter()
        .filter(|r| r.kind == NameKind::Device)
        .filter_map(|r| {
            let full = r.tag(&texts);
            // A tag kept verbatim (`=A1=B2-K1`) has no name in its row: the last level of the whole tag.
            let name = if r.is_irregular() { Dt::parse(&full).name } else { r.name.trim().to_string() };
            (full.trim() == tag || name == tag).then_some((full, r.id))
        })
        .collect();
    if devices.is_empty() {
        return Err(tr_fmt!("No device {}", tag));
    }
    let names = names(&prj);
    let texts: Vec<(String, String)> = on.files().into_iter().map(|f| read(&f).map(|b| (on.name_of(&f), String::from_utf8_lossy(&b).into_owned()))).collect::<Result<_, _>>()?;
    let files: Vec<(&str, Vec<&str>)> = texts.iter().map(|(name, text)| (name.as_str(), text.lines().collect())).collect();
    let mut found = Vec::new();
    for (full, id) in &devices {
        let quoted = serde_json::to_string(full).unwrap_or_default();
        let key = &quoted[1..quoted.len() - 1];
        let mut places = Vec::new();
        for (file, lines) in &files {
            // The rows of a table by device in a group file are keyed by the id of their device (`"0.17"`).
            let rows = storage::group_kind(file).is_some_and(|kind| storage::BY_DEVICE.contains(&kind));
            for (i, line) in lines.iter().enumerate() {
                let row = |k: &str, value: &str| rows && value.trim_start().starts_with('{') && storage::parse_id_key(k) == Some(*id);
                let names_device = pairs(line).iter().any(|&(k, value)| k == key || k == "tag" && value.starts_with(&quoted) || k == "id" && numbers(value).first() == Some(id) || key_ids(k).contains(id) || row(k, value));
                if names_device {
                    let shown: Vec<String> = lines[record(lines, i)].iter().map(|l| named_line(l, &names)).collect();
                    places.push(json!({ "file": file, "line": i + 1, "record": shown.join("\n") }));
                }
            }
        }
        found.push(json!({ "tag": full, "places": places }));
    }
    Ok(json!({ "devices": found }))
}

fn file_schemas(s: &mut Session, a: &Args) -> Result<Value, String> {
    let write = |path: &Path, text: &[u8]| std::fs::write(path, text).map_err(|e| tr_fmt!("Cannot write {}: {}", fsys::display_path(path), openecraft_i18n::io_error(&e)));
    let make = |dir: &Path| std::fs::create_dir_all(dir).map_err(|e| tr_fmt!("Cannot write {}: {}", fsys::display_path(dir), openecraft_i18n::io_error(&e)));
    let (dir, on, schemas) = match (a.str("path"), a.str("project")) {
        (Some(path), None) => (PathBuf::from(path), None, schemas(&Project::default())?),
        (None, Some(project)) => {
            let on = OnDisk::named(Path::new(project))?;
            s.files_current(&on.dir)?;
            let schemas = schemas(&on.open()?)?;
            (on.dir.join(CACHE).join(SCHEMAS), Some(on), schemas)
        }
        _ => return Err(tr("Give either path or project").to_string()),
    };
    make(&dir)?;
    for (kind, text) in &schemas {
        write(&dir.join(format!("{kind}.schema.json")), text.as_bytes())?;
    }
    let mut out = json!({ "path": fsys::display_path(&dir), "schemas": schemas.keys().collect::<Vec<_>>() });
    if let Some(on) = on {
        // The cache folder ignores itself, as the open cache makes it.
        let ignore = on.dir.join(CACHE).join(".gitignore");
        if !ignore.exists() {
            write(&ignore, b"*\n")?;
        }
        let settings = on.dir.join(".vscode").join("settings.json");
        let made = !settings.exists();
        if made {
            make(&on.dir.join(".vscode"))?;
            let text = serde_json::to_string_pretty(&schema::editor_settings(&format!("{CACHE}/{SCHEMAS}"))).map_err(|e| e.to_string())? + "\n";
            write(&settings, text.as_bytes())?;
        }
        out["settings"] = json!({ "path": fsys::display_path(&settings), "written": made });
    }
    Ok(out)
}

/// The folder of the schemas of a project in its cache folder.
const SCHEMAS: &str = "schemas";

/// The schema of each kind of file (`storage::schema`), learnt from the files of the demo and
/// every example project, each written as a split project and as a project folder, with the
/// property definitions of `defs`.
pub(crate) fn schemas(defs: &Project) -> Result<std::collections::BTreeMap<String, String>, String> {
    schema::schemas(sample_files()?.iter().map(|(name, content)| (name.as_str(), content.as_slice())), defs)
}

/// The names and contents of project files.
type Files = Vec<(String, Vec<u8>)>;

/// The files of the demo and every example project the schemas are learnt from, made once.
fn sample_files() -> Result<&'static [(String, Vec<u8>)], String> {
    static FILES: std::sync::OnceLock<Result<Files, String>> = std::sync::OnceLock::new();
    let made = FILES.get_or_init(|| {
        let projects = std::iter::once(sample::demo_project()).chain(sample::EXAMPLES.iter().map(|e| (e.build)()));
        let mut files = Vec::new();
        for prj in projects {
            let manifest = layout::Manifest { name: prj.info.name.clone(), format: prj.file_format(), layout: layout::FOLDER_LAYOUT, id: prj.info.id.clone(), standards: vec![library::STANDARD.into()] };
            files.push((format!("project.{}", layout::EXT), serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?));
            files.extend(schema::files_of(&prj)?);
        }
        Ok(files)
    });
    made.as_deref().map_err(Clone::clone)
}

#[cfg(test)]
mod tests;
