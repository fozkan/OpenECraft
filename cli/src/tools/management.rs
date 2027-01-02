//! Project management tools: project database, batch changes of project properties,
//! subprojects, model options, archives, version conversion, verification and reorganisation.

use super::{optional, param, Args, Kind, Tool};
use crate::session::{Session, Upgrade};
use openecraft_core::archive::{self, ArchiveOptions, ARCHIVE_EXT};
use openecraft_core::project_copy;
use openecraft_core::projects::{self, Batch, Database, Entry};
use openecraft_core::rescue::Rescue;
use openecraft_core::storage::{merge, INDEX_EXT};
use openecraft_core::store::{layout, is_split_index, undecided, ArchiveStore, FolderStore, ProjectFolder, ProjectFolderStore};
use openecraft_core::{restore, subproject, transfer, working_sections};
use openecraft_core::working_copy;
use openecraft_git::setup::{register_post_merge, register_settings, Hook, HookState, Program, Settings};
use openecraft_git::merge_check::{renumber_args, this_computer};
use openecraft_git::{in_work_tree, repository_git};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use openecraft_api::builtin::management::{page_list};
use openecraft_api::builtin::pages::adapt;

mod check_merged;
mod merge_check;
mod merge_renumber;

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "index_projects",
        help: tr_const!("Reads the project files and archives of a folder (and its subfolders) into the project database"),
        params: &[
            param("folder", Kind::Str, tr_const!("Folder with project files")),
            optional("database", Kind::Str, tr_const!("Project database file (JSON) to update")),
            optional("verify", Kind::Bool, tr_const!("Also verify each project (slower)")),
        ],
        needs_project: false,
        run: index_projects,
    },
    Tool {
        name: "search_projects",
        help: tr_const!("Finds projects in the project database or a folder: terms separated by ';', each key=value, key~text or plain text"),
        params: &[
            optional("query", Kind::Str, tr_const!("Search terms, e.g. company=ACME; customer~plant; conveyor")),
            optional("database", Kind::Str, tr_const!("Project database file (JSON)")),
            optional("folder", Kind::Str, tr_const!("Folder with project files (instead of a database; default: the current folder)")),
        ],
        needs_project: false,
        run: search_projects,
    },
    Tool {
        name: "batch_project_properties",
        help: tr_const!("Changes project properties in many project files at once (fields name, description, company, creator, date, revision or project properties)"),
        params: &[
            optional("files", Kind::Str, tr_const!("Project files, separated by ';'")),
            optional("folder", Kind::Str, tr_const!("All project files of a folder")),
            optional("query", Kind::Str, tr_const!("Only the projects that match these search terms")),
            optional("set", Kind::Object, tr_const!("Values to set (name: value; an empty value removes a property)")),
            optional("remove", Kind::Str, tr_const!("Properties to remove, separated by ','")),
            optional("replace", Kind::Str, tr_const!("Field or property whose value is searched ('*' for all)")),
            optional("find", Kind::Str, tr_const!("Text to replace")),
            optional("with", Kind::Str, tr_const!("Replacement text")),
            optional("rename", Kind::Object, tr_const!("Properties to rename (old name: new name)")),
            optional("dry_run", Kind::Bool, tr_const!("Only show the changes, write nothing")),
        ],
        needs_project: false,
        run: batch_project_properties,
    },
    Tool {
        name: "run_script",
        help: tr_const!("Runs the same steps on several projects one after another, unattended: opens each project, runs the steps on it and writes it back, with a result and a log for each project. A failed project stops the run unless on_error is continue; the command line then ends with a non-zero exit status"),
        params: &[
            optional("steps", Kind::List, tr_const!("The commands in their order, tools such as check, export and save_project too: [{\"command\": \"set_project_info\", \"args\": {\"company\": \"ACME\"}}, …]; {project} in a value is the file name of the project without its extension")),
            optional("script", Kind::Str, tr_const!("Script file with the steps as JSON: a list of steps or an object with steps")),
            optional("files", Kind::Str, tr_const!("Project files, separated by ';'")),
            optional("folder", Kind::Str, tr_const!("All project files of a folder")),
            optional("on_error", Kind::Str, tr_const!("What a failed project does to the run: stop (default; the projects after it are skipped) or continue")),
            optional("dry_run", Kind::Bool, tr_const!("Write no project: the changes of the steps are dropped and listed for each object")),
            super::project::UPGRADE,
            optional("output", Kind::Str, tr_const!("Folder for the log of each project (<project file>.log)")),
        ],
        needs_project: false,
        run: run_script,
    },
    Tool {
        name: "rescue_project",
        help: tr_const!("Saves a copy of a project that cannot be saved or opened because it holds numbers no file can hold (NaN, infinity, too large): drawn positions get their default, values with a \"not set\" are not set, all others need a value. Without output it lists the numbers; the list stays in the copy with who entered the values. The original is not changed"),
        params: &[
            optional("path", Kind::Str, tr_const!("Project file, archive or project folder (.oecproj) that cannot be opened; default: the open project")),
            optional("output", Kind::Str, tr_const!("New project file, archive or .oecproj for the copy")),
            optional("values", Kind::Object, tr_const!("The numbers for the fields listed as needing one, e.g. {\"electrical.supply.voltage\": 400}; null: nobody knows it, where may_be_unknown says so")),
        ],
        needs_project: false,
        run: rescue_project,
    },
    Tool {
        name: "copy_project",
        help: tr_const!("Copies projects into a folder, the whole project or a part of it (scope); without files the open project is copied"),
        params: &[
            param("folder", Kind::Str, tr_const!("Folder the copies go into")),
            optional("files", Kind::Str, tr_const!("Project files, project folders, split projects or archives to copy, separated by ';'")),
            optional("scope", Kind::Str, tr_const!("What the copy holds: full (default), without_reports, header (header data only) or interactive (header data and interactive pages)")),
            optional("name", Kind::Str, tr_const!("Name of the copy and its file (one project only), without the characters file systems refuse")).no_file(),
        ],
        needs_project: false,
        run: copy_project,
    },
    Tool {
        name: "archive_project",
        help: tr_const!("Writes the project into an archive (.oecz: project, manifest, embedded files, optionally a PDF)"),
        params: &[
            param("path", Kind::Str, tr_const!("Archive file (.oecz)")),
            optional("comment", Kind::Str, tr_const!("Comment stored in the archive")),
            optional("pdf", Kind::Bool, tr_const!("Add a PDF of all pages")),
            optional("compact", Kind::Bool, tr_const!("Leave out checkpoints, release projects and wiring marks")),
            optional("no_history", Kind::Bool, tr_const!("Leave out the history of the project folder (who changed what and when)")),
            optional("scope", Kind::Str, tr_const!("What the archive holds: full (default), without_reports, header (header data only) or interactive (header data and interactive pages)")).no_file(),
        ],
        needs_project: true,
        run: archive_project,
    },
    Tool {
        name: "archive_info",
        help: tr_const!("Shows the manifest of a project archive and, with a folder, what restoring it there would replace, remove and add"),
        params: &[
            param("path", Kind::Str, tr_const!("Archive file (.oecz)")),
            optional("folder", Kind::Str, tr_const!("Folder the archive would be restored into")),
        ],
        needs_project: false,
        run: archive_info,
    },
    Tool {
        name: "restore_archive",
        help: tr_const!("Restores a project archive into a new or empty folder as a project folder; with replace also over the project of the folder, which is kept beside it"),
        params: &[
            param("path", Kind::Str, tr_const!("Archive file (.oecz)")),
            param("folder", Kind::Str, tr_const!("Folder of the restored project")),
            optional("replace", Kind::Bool, tr_const!("Replace the project that is in the folder; it is moved beside it and named in the messages")),
        ],
        needs_project: false,
        run: restore_archive,
    },
    Tool {
        name: "convert_project",
        help: tr_const!("Converts a project to the current file format, or to another way of storing it: project file, split project (a folder for version control) or archive; older versions of OpenECraft, also those of colleagues, cannot open the upgraded project"),
        params: &[
            param("path", Kind::Str, tr_const!("Project file (.oec), project folder (.oecproj), index of a split project (.oecp) or archive (.oecz)")),
            optional("output", Kind::Str, tr_const!("Project file to write (default: the file itself; archives: next to it as .oec)")),
            optional("format", Kind::Str, tr_const!("What to write: oec (project file), oecproj (project folder in a folder of its own), oecp (split project in a folder of its own) or oecz (archive); default: by the extension of the output")).no_file(),
        ],
        needs_project: false,
        run: convert_project,
    },
    Tool {
        name: "reorganize_project",
        help: tr_const!("Rewrites every file of a project folder in the current layout after keeping a copy of the folder beside it, removes the files of pages and records the project no longer has, and checks the project data"),
        params: &[optional("path", Kind::Str, tr_const!("Manifest of the project folder (.oecproj; default: the open project)"))],
        needs_project: false,
        run: reorganize_project,
    },
    Tool {
        name: "merge_project_file",
        help: tr_const!("Merges two versions of a file of a split project record by record (the merge driver of git): the result replaces the file of this side; where both sides differ its values stay and the command fails"),
        params: &[
            param("base", Kind::Str, tr_const!("File of the common ancestor (%O of git)")),
            param("ours", Kind::Str, tr_const!("File of this side, replaced by the result (%A of git)")),
            param("theirs", Kind::Str, tr_const!("File of the other side (%B of git)")),
            param("name", Kind::Str, tr_const!("Path of the file in the project (%P of git): its name says how it is merged")).no_file(),
        ],
        needs_project: false,
        run: merge_project_file,
    },
    Tool {
        name: "setup_git",
        help: tr_const!("Sets up the git repository of a project folder for OpenECraft: registers the merge driver (merge_project_file), so that changes to different records of one file merge without a conflict, long paths on Windows, and a git hook (post-merge) that runs check_merged after every merge; a hook already there is kept"),
        params: &[
            optional("path", Kind::Str, tr_const!("Folder in the git work tree (default: the folder of the open project, on the command line the current folder)")),
            optional("program", Kind::Str, tr_const!("The command line program git runs as the merge driver (default: this program)")),
            optional("workflow", Kind::Bool, tr_const!("Also writes .github/workflows/openecraft.yml, a GitHub workflow that checks the project in the folder on every pull request and shows the changed pages; a file already there is kept")),
        ],
        needs_project: false,
        run: setup_git,
    },
    Tool {
        name: "resolve_client_clash",
        help: tr_const!("Before a merge of a project folder or split project in git, after git fetch or after a pull that stopped on the client file and was aborted: when the other side took the client number of this working copy too (two copies that took it before either pushed), this copy takes a new number and renumbers its objects that were not pushed (that the merge base with the revision given does not have: objects pushed only to another branch are renumbered too), with every reference to them; commit the changed files, then merge (git pull --no-rebase: a rebase replays the commits from before the renumbering)"),
        params: &[optional("theirs", Kind::Str, tr_const!("Git revision of the other side (default: the upstream branch of the current one)")).no_file()],
        needs_project: true,
        run: resolve_client_clash,
    },
    merge_check::TOOL,
    merge_renumber::TOOL,
    check_merged::TOOL,
    Tool {
        name: "extract_subproject",
        help: tr_const!("Takes pages out as a subproject file; they stay locked here until the subproject is inserted again"),
        params: &[
            param("name", Kind::Str, tr_const!("Subproject name")),
            param("path", Kind::Str, tr_const!("Subproject file to write (.oec)")),
            optional("pages", Kind::Str, tr_const!("Page names, separated by ','")),
            optional("structure", Kind::Str, tr_const!("Pages whose structure starts with this, e.g. =A1+CAB1")),
            optional("description", Kind::Str, tr_const!("Description")),
        ],
        needs_project: true,
        run: extract_subproject,
    },
    Tool {
        name: "insert_subproject",
        help: tr_const!("Inserts an edited subproject: its pages replace the pages taken out"),
        params: &[param("path", Kind::Str, tr_const!("Subproject file (.oec)"))],
        needs_project: true,
        run: insert_subproject,
    },
    Tool {
        name: "copy_pages_from_project",
        help: tr_const!("Copies pages of another project file into this project with new ids, drawn in this project's standard: symbols, parts, plot frames, title blocks, report schemes and layers of the same name stay this project's; only those it lacks are copied. Pages of the panel layout and of buildings chosen by structure are skipped"),
        params: &[
            param("path", Kind::Str, tr_const!("Project file to copy from")),
            optional("pages", Kind::Str, tr_const!("Page names, separated by ','")),
            optional("structure", Kind::Str, tr_const!("Pages whose structure starts with this, e.g. =A1+CAB1")),
            openecraft_core::exporters::WORKING_SECTION,
            optional("after", Kind::Str, tr_const!("Page after which the copies are inserted (default: at the end)")),
            optional("tag_map", Kind::Str, tr_const!("New device tags for the copies as old=new, separated by ',', e.g. -K1=-K11,-Q2=-Q12")),
            optional("without_parts", Kind::Bool, tr_const!("Copies the devices and cables without their parts")),
            optional("fit_structure", Kind::Bool, tr_const!("Leaves out the structure aspects the pages of this project do not use")),
            adapt::ASSIGNMENT, adapt::FUNCTION, adapt::INSTALLATION, adapt::LOCATION, adapt::OTHER, adapt::PRODUCT, adapt::DOCUMENT,
            adapt::ADAPT, adapt::OVERWRITE, adapt::AUTOMATIC_NAMES,
        ],
        needs_project: true,
        run: copy_pages_from_project,
    },
];

/// Ways to store a project (`convert_project`).
const FORMATS: [&str; 4] = ["oec", INDEX_EXT, ARCHIVE_EXT, layout::EXT];

pub(crate) fn today() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    openecraft_parts::date_from_unix(secs)
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e)))
}

pub(super) fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    openecraft_core::fsys::save_file(path, bytes).map_err(|e| tr_fmt!("Cannot write {}: {}", path.display(), openecraft_i18n::io_error(&e)))
}

/// Project files of a folder and its subfolders.
fn project_files(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut dirs = vec![folder.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|e| tr_fmt!("Cannot read {}: {}", dir.display(), openecraft_i18n::io_error(&e)))?;
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                dirs.push(path);
            } else if projects::is_project_file(&path.to_string_lossy()) {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

fn scan(s: &Session, folder: &str, verify: Option<openecraft_core::verify::Analyse>) -> Result<Vec<Entry>, String> {
    Ok(project_files(Path::new(folder))?.iter().filter(|p| open_to(s, p)).map(|p| Entry::load(&p.display().to_string(), verify)).collect())
}

fn index_projects(s: &mut Session, a: &Args) -> Result<Value, String> {
    let folder = a.req("folder");
    let found = scan(s, folder, a.flag("verify").then_some(openecraft_analysis::checked_analysis as openecraft_core::verify::Analyse))?;
    let mut db = match a.str("database") {
        Some(path) if Path::new(path).exists() => Database::from_json(&String::from_utf8_lossy(&read(Path::new(path))?))?,
        _ => Database::default(),
    };
    db.update_folder(&Path::new(folder).display().to_string(), found.clone());
    if let Some(path) = a.str("database") {
        super::write_output(path, db.to_json())?;
    }
    Ok(json!({ "projects": found, "total": db.entries.len() }))
}

fn search_projects(s: &mut Session, a: &Args) -> Result<Value, String> {
    let db = match (a.str("database"), a.str("folder")) {
        (Some(path), _) => Database::from_json(&String::from_utf8_lossy(&read(Path::new(path))?))?,
        (None, folder) => {
            let folder = folder.unwrap_or(".");
            Database { folders: vec![folder.into()], entries: scan(s, folder, None)? }
        }
    };
    Ok(json!(db.search(a.str("query").unwrap_or_default())))
}

fn batch_project_properties(s: &mut Session, a: &Args) -> Result<Value, String> {
    let mut b = Batch { program: Some(s.program_name()), ..Default::default() };
    if let Some(Value::Object(set)) = a.value("set") {
        for (k, v) in set {
            let v = match v {
                Value::String(s) => s.clone(),
                Value::Null => String::new(),
                other => other.to_string(),
            };
            b.set.insert(k.clone(), v);
        }
    }
    b.remove = a.str("remove").unwrap_or_default().split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
    if let Some(key) = a.str("replace") {
        b.replace.push((key.into(), a.str("find").unwrap_or_default().into(), a.str("with").unwrap_or_default().into()));
    }
    if let Some(Value::Object(rename)) = a.value("rename") {
        b.rename = rename.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string())).collect();
    }
    if b.is_empty() {
        return Err(tr("Nothing to change: pass set, remove, replace or rename").into());
    }
    let mut files: Vec<PathBuf> = a.str("files").unwrap_or_default().split(';').map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect();
    if let Some(folder) = a.str("folder") {
        files.extend(project_files(Path::new(folder))?.into_iter().filter(|f| open_to(s, f)));
    }
    if files.is_empty() {
        return Err(tr("Pass files or a folder").into());
    }
    let (query, dry, date) = (a.str("query").unwrap_or_default(), a.flag("dry_run"), today());
    let by = projects::By { origin: s.origin, author: s.new_writer().author.clone() };
    let mut out = Vec::new();
    for path in files {
        let name = path.display().to_string();
        let open = open_folder(s, &path);
        // The files of the folder open here lag behind its steps.
        let entry = || if open { s.main().map(|prj| Entry::of(&name, prj, None)).unwrap_or_default() } else { Entry::load(&name, None) };
        if !query.is_empty() && !entry().matches(query) {
            continue;
        }
        let applied = match open {
            // The project folder open here: a step of its own history, written as every other one.
            true => batch_on_open(s, &b, dry),
            false => b.apply_on_disk(&name, &date, !dry, Some((openecraft_pdf::pdf::document_with, &|p: &openecraft_core::model::Project| s.plugins.reports_of(p))), &by).map(|done| {
                done.notes.into_iter().for_each(|note| s.warn(note));
                (done.changes, done.entry.is_some())
            }),
        };
        match applied {
            Ok((changes, written)) => out.push(json!({ "file": name, "changes": changes, "written": written })),
            Err(e) => {
                let mut item = json!({ "file": name, "error": e });
                // A file of an older format is not rewritten: say how to upgrade it here.
                let entry = Entry::load(&name, None);
                if entry.error.is_empty() && entry.format < openecraft_core::model::FORMAT {
                    item["upgrade"] = if entry.archive {
                        json!(tr("Convert the archive with convert_project first"))
                    } else {
                        json!(format!("{}. {}", tr("Open it with upgrade and save it, or convert it with convert_project"), crate::session::older_versions()))
                    };
                }
                out.push(item);
            }
        }
    }
    Ok(json!(out))
}

/// Whether `path` is the manifest of the project folder open here, also while the session is on a branch of it.
fn open_folder(s: &Session, path: &Path) -> bool {
    layout::is_manifest(path) && s.branch_manifest().is_some_and(|own| crate::session::same_file(&own, path))
}

/// The batch as one step of the open project folder; the folder is written with the end of the tool.
fn batch_on_open(s: &mut Session, b: &Batch, dry: bool) -> Result<(Vec<projects::Change>, bool), String> {
    if s.path.as_deref() != s.branch_manifest().as_deref() {
        return Err(tr("The project folder is open here on a branch: switch back to the project first").into());
    }
    if dry {
        return Ok((b.apply(&mut s.project()?.clone())?, false));
    }
    if let Some(why) = s.not_written() {
        return Err(why);
    }
    let changes = s.edit_typed(projects::BATCH_COMMAND, |prj| {
        let mut next = prj.clone();
        let changes = b.apply(&mut next)?;
        Ok((next, changes))
    })?;
    let written = !changes.is_empty();
    Ok((changes, written))
}

/// A step of `run_script`: the tool or command and its parameters.
type Step = (String, Map<String, Value>);

/// The steps given as `steps` or in the file `script`; exactly one of them.
pub(super) fn listed_steps(a: &Args) -> Result<Vec<Value>, String> {
    // Empty values, as MCP clients send for those not given, are none.
    let steps = a.value("steps").filter(|v| !v.is_null() && v.as_array().is_none_or(|l| !l.is_empty()));
    let script = a.str("script").map(str::trim).filter(|p| !p.is_empty());
    let listed = match (steps, script) {
        (Some(steps), None) => steps.clone(),
        (None, Some(path)) => {
            let bytes = read(Path::new(path))?;
            // A script saved by Windows tools may start with a byte order mark.
            let text = String::from_utf8_lossy(&bytes);
            match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).map_err(|e| tr_fmt!("{} is no script of steps as JSON: {}", path, e))? {
                Value::Object(mut o) => o.remove("steps").unwrap_or_default(),
                v => v,
            }
        }
        _ => return Err(tr("Pass either steps or a script").into()),
    };
    let Value::Array(list) = listed else { return Err(tr("The steps are a list: [{\"command\": …, \"args\": {…}}, …]").into()) };
    Ok(list)
}

/// The steps of `run_script` from `steps` or the file `script`, checked before any project is opened.
fn script_steps(s: &Session, a: &Args) -> Result<Vec<Step>, String> {
    let list = listed_steps(a)?;
    let mut out = Vec::new();
    for (i, step) in list.iter().enumerate() {
        let name = step.get("command").and_then(Value::as_str).unwrap_or_default();
        let mut args = match step.get("args") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(args)) => args.clone(),
            Some(_) => return Err(tr_fmt!("Step {}: args is an object", i)),
        };
        if name == "run_script" {
            return Err(tr_fmt!("Step {}: a script does not run run_script", i));
        }
        if name == "save_project" && a.flag("dry_run") {
            return Err(tr_fmt!("Step {}: a dry run writes no project, not with save_project either", i));
        }
        let entry = super::lookup(s, name);
        // A stored script is one of the project the step runs on, which is not open yet: looked up and checked there.
        let stored = name.starts_with(openecraft_core::model::scripts::COMMAND_PREFIX) && (entry.is_none() || super::is_script(s, name));
        if entry.is_none() && !stored {
            return Err(openecraft_api::coded(openecraft_api::ErrorKind::NotFound, tr_fmt!("Step {}: unknown command {}", i, name)));
        }
        crate::mcp::check_step(s, name, &args).map_err(|e| openecraft_api::coded(openecraft_api::kind_of(&e), tr_fmt!("Step {} ({}): {}", i, name, e)))?;
        let Some(entry) = entry.filter(|_| !stored) else {
            out.push((name.to_string(), args));
            continue;
        };
        openecraft_api::params::check(entry.params(), &openecraft_api::builtin::current_names(name, &args)).map_err(|e| openecraft_api::coded(openecraft_api::kind_of(&e), tr_fmt!("Step {} ({}): {}", i, name, e)))?;
        // The steps name their files as they would alone; the scheme of `check` when the project it may name is open.
        if let Some(limits) = s.mcp_limits().filter(|_| name != "check") {
            crate::mcp::confine_call(&limits, None, name, entry.params(), &mut args)?;
        }
        out.push((name.to_string(), args));
    }
    Ok(out)
}

/// `run_script`: the steps on each project in a session of its own, so that the project open in this one stays.
fn run_script(s: &mut Session, a: &Args) -> Result<Value, String> {
    let steps = script_steps(s, a)?;
    // Each project with the name of its log: its path in the folder, so that projects of the same name in
    // different subfolders keep their own.
    let mut files: Vec<(PathBuf, PathBuf)> = a.str("files").unwrap_or_default().split(';').map(str::trim).filter(|f| !f.is_empty()).map(|f| (PathBuf::from(f), PathBuf::from(Path::new(f).file_name().unwrap_or_default()))).collect();
    if let Some(folder) = a.str("folder").filter(|f| !f.trim().is_empty()) {
        files.extend(run_files(Path::new(folder))?.into_iter().filter(|(f, _)| open_to(s, f)));
    }
    if files.is_empty() {
        return Err(tr("Pass files or a folder").into());
    }
    // The folder this MCP server hosts: the run would ask this server, busy with the run, to fold it, and files
    // written beside the host would be lost to its next fold.
    if let Some((file, _)) = files.iter().find(|(f, _)| s.hosts_path(f)) {
        return Err(tr_fmt!("{} is the project folder open here: change it with the tools, or open another project first", file.display()));
    }
    let keep_going = match a.str("on_error").map(str::trim).filter(|v| !v.is_empty()).unwrap_or("stop") {
        "stop" => false,
        "continue" => true,
        other => return Err(openecraft_api::coded(openecraft_api::ErrorKind::NotFound, tr_fmt!("on_error is stop or continue, not {}", other))),
    };
    let logs = a.str("output").filter(|o| !o.trim().is_empty()).map(PathBuf::from);
    let (mut results, mut failed, mut stopped_at) = (Vec::new(), 0, None::<String>);
    for (file, log_name) in &files {
        let name = file.display().to_string();
        let result = match &stopped_at {
            Some(at) => json!({ "file": name, "skipped": true, "log": [format!("skipped: the run stopped at {at}")] }),
            None => {
                let mut run = s.lend();
                run.dry_run = a.flag("dry_run");
                // A project folder too is written once, after the last step: a step that fails leaves it as it was.
                run.hold_writes = true;
                let result = run_on_project(&mut run, file, &steps, a.flag("upgrade"));
                s.give_back(run);
                if result["ok"] == false {
                    failed += 1;
                    stopped_at = (!keep_going).then(|| name.clone());
                }
                result
            }
        };
        if let Some(dir) = &logs {
            let lines: Vec<&str> = result["log"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let mut log = dir.join(log_name).into_os_string();
            log.push(".log");
            let log = PathBuf::from(log);
            if let Some(parent) = log.parent() {
                std::fs::create_dir_all(parent).map_err(|e| tr_fmt!("Cannot write {}: {}", parent.display(), openecraft_i18n::io_error(&e)))?;
            }
            super::write_output(&log, format!("{}\n", lines.join("\n")))?;
        }
        results.push(result);
    }
    let mut out = json!({ "projects": results.len(), "failed": failed, "results": results });
    // `{project}` is the file name: projects of the same name would write the same files.
    let mut stems: Vec<String> = files.iter().map(|(f, _)| f.file_stem().unwrap_or_default().to_string_lossy().to_lowercase()).collect();
    stems.sort();
    if let Some(same) = stems.windows(2).find(|w| w[0] == w[1]).filter(|_| steps.iter().any(|(_, args)| Value::Object(args.clone()).to_string().contains("{project}"))) {
        out["warning"] = json!(tr_fmt!("Several projects have the file name {}: the files the steps name after it are the same for them", same[0]));
    }
    Ok(out)
}

/// Whether the file found in a folder may be read and changed: an agent names no file outside its root or in the folders
/// of the plugins, so one that names a folder with a link out of the root, or around them, does not reach those either.
fn open_to(s: &Session, file: &Path) -> bool {
    s.may_use(file).is_ok()
}

/// The projects of `folder` and its subfolders for `run_script`, with their paths in it; not the kept originals of
/// upgraded projects (`.bak`), hidden folders (`.git`, `.cache`) and archives, which are not written back.
fn run_files(folder: &Path) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let kept = |c: std::path::Component| {
        let name = c.as_os_str().to_string_lossy();
        name.starts_with('.') || name.to_lowercase().ends_with(".bak")
    };
    Ok(project_files(folder)?
        .into_iter()
        .filter(|f| !f.extension().is_some_and(|e| e.eq_ignore_ascii_case(ARCHIVE_EXT)))
        .filter_map(|f| {
            let rel = f.strip_prefix(folder).ok()?.to_path_buf();
            (!rel.parent().is_some_and(|p| p.components().any(kept))).then_some((f, rel))
        })
        .collect())
}

/// One project of `run_script`: its result with the answers of the steps and its log (lines for people and
/// scripts, not translated); a failure names the step (counted from 0, `write` for writing the project back, none
/// when it did not open) and the code of its error.
fn run_on_project(run: &mut Session, file: &Path, steps: &[Step], upgrade: bool) -> Value {
    let (mut answers, mut log) = (Vec::new(), vec![format!("open {}", file.display())]);
    let project = file.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let (mut step, mut opened) = (Value::Null, None);
    let mut ran = || -> Result<(), String> {
        run.open_as(&file.display().to_string(), if upgrade { Upgrade::Agreed } else { Upgrade::Convert })?;
        // What opening found, before the first step clears it.
        log.extend(run.take_warnings());
        // A dry run tells what the steps would change.
        if run.dry_run {
            opened = Some(run.project()?.clone());
        }
        let start = run.state();
        for (i, (name, step_args)) in steps.iter().enumerate() {
            step = json!(i);
            let entry = super::lookup(run, name).ok_or_else(|| openecraft_api::coded(openecraft_api::ErrorKind::NotFound, tr_fmt!("Unknown command: {}. Run openecraft-cli help for a list.", name)))?;
            let mut args: Map<String, Value> = step_args.iter().map(|(k, v)| (k.clone(), with_project(v, &project))).collect();
            // A file name of dots would lead out of the folder a path names.
            if &args != step_args && (project.contains(['/', '\\']) || project.chars().all(|c| c == '.')) {
                return Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, tr_fmt!("The file name {} cannot name the files of the steps", project)));
            }
            // The files named after the project and those of the steps of a batch stay in the folder of the MCP server too.
            if let Some(limits) = run.mcp_limits() {
                crate::mcp::confine_files(run, &limits, name, &mut args)?;
            }
            answers.push(super::call(run, entry, &args)?);
            log.push(format!("{name}: ok"));
        }
        // The steps are one batch for the report blocks that are out of date.
        run.take_warnings();
        if let Some(start) = start {
            run.regenerate_after(start);
        }
        log.extend(run.take_warnings());
        step = json!("write");
        if !run.dry_run && run.unsaved() {
            run.write_back()?;
            log.push("written".into());
            log.extend(run.take_warnings());
        }
        Ok(())
    };
    let outcome = ran();
    let mut out = json!({ "file": file.display().to_string(), "ok": outcome.is_ok(), "results": answers });
    if let (Ok(()), Some(before), Ok(after)) = (&outcome, &opened, run.project()) {
        out["changes"] = openecraft_api::output::changes_json(before, after);
    }
    if let Err(e) = outcome {
        let code = openecraft_api::kind_of(&e).code();
        let at = match &step {
            Value::Number(i) => i.as_u64().and_then(|i| steps.get(i as usize)).map(|(name, _)| name.clone()),
            Value::String(w) => Some(w.clone()),
            _ => None,
        };
        log.push(match at {
            Some(at) => format!("{at}: failed ({code}): {e}"),
            None => format!("failed ({code}): {e}"),
        });
        out["error"] = json!(e);
        out["code"] = json!(code);
        out["step"] = step;
    }
    out["log"] = json!(log);
    out
}

/// `{project}` in the texts of `value` replaced by `project`.
fn with_project(value: &Value, project: &str) -> Value {
    match value {
        Value::String(text) => Value::String(text.replace("{project}", project)),
        Value::Array(list) => Value::Array(list.iter().map(|v| with_project(v, project)).collect()),
        Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), with_project(v, project))).collect()),
        other => other.clone(),
    }
}

fn rescue_project(s: &mut Session, a: &Args) -> Result<Value, String> {
    let given = |key: &str| a.str(key).map(str::trim).filter(|v| !v.is_empty()).map(PathBuf::from);
    let path = given("path").map(|path| if path.is_dir() { projects::dropped_project(&path, |_| false).unwrap_or(path) } else { path });
    let rescue = match &path {
        Some(path) => Rescue::of_path(path)?,
        None => Rescue::of_project(s.project()?)?,
    };
    let Some(rescue) = rescue else { return Err(tr("The project holds no number that keeps it from being saved or opened").into()) };
    let rescue = rescue.by_program(s.program_name());
    let asked: Vec<&str> = rescue.asked().iter().map(|m| m.path.as_str()).collect();
    let numbers: Vec<Value> = rescue.missing().iter().map(|m| json!({ "field": m.path, "place": m.place, "needs_value": asked.contains(&m.path.as_str()), "may_be_unknown": m.rule.may_lack() })).collect();
    let Some(output) = given("output") else { return Ok(json!({ "numbers": numbers })) };
    s.may_replace_other(&output)?;
    let mut values = std::collections::BTreeMap::new();
    for (field, value) in a.value("values").and_then(Value::as_object).into_iter().flatten() {
        let number = value.as_f64();
        if number.is_none() && !value.is_null() {
            return Err(tr_fmt!("The value of {} is no number", field));
        }
        values.insert(field.clone(), number);
    }
    let replaced = rescue.write(&values, &s.program_name(), &today(), &output)?;
    Ok(json!({ "output": output.display().to_string(), "replaced": replaced }))
}

fn copy_project(s: &mut Session, a: &Args) -> Result<Value, String> {
    let folder = a.req("folder").trim();
    if folder.is_empty() {
        return Err(tr("Give the folder the copies go into").into());
    }
    let to = Path::new(folder);
    // Empty values, as MCP clients send for those not given, are none.
    let given = |key: &str| a.str(key).filter(|v| !v.trim().is_empty());
    let scope = project_copy::Scope::parse(given("scope").unwrap_or("full"))?;
    let name = given("name");
    let files: Vec<PathBuf> = a.str("files").unwrap_or_default().split(';').map(str::trim).filter(|f| !f.is_empty()).map(PathBuf::from).collect();
    if files.len() > 1 && name.is_some() {
        return Err(tr("A name is given to the copy of one project only").into());
    }
    // The copy of an archive with a PDF gets a PDF again.
    let opts = ArchiveOptions { date: today(), pdf: Some(openecraft_pdf::pdf::document_with), ..Default::default() };
    if files.is_empty() {
        // The open project as it is now, unsaved changes included; an open archive is
        // copied as an archive; without a file it is named after the project.
        let prj = s.project()?;
        let src = s.path.clone().or_else(|| s.archive.clone()).unwrap_or_else(|| PathBuf::from(projects::file_name(&prj.info.name, layout::EXT)));
        let bytes = s.archive.as_deref().filter(|a| *a == src).and_then(|a| std::fs::read(a).ok()).filter(|b| archive::is_archive(b));
        let reports = s.plugins.reports_of(prj);
        let copy = project_copy::copy(prj, scope);
        let pages = copy.pages.len();
        let original = project_copy::Original { path: &src, archive: bytes.as_deref() };
        let copied = project_copy::write_copy(copy, &original, scope, to, name, &opts, &reports)?;
        return Ok(json!([with_left_out(json!({ "file": copied.path.display().to_string(), "scope": scope.key(), "pages": pages }), &copied.left_out)]));
    }
    let mut out = Vec::new();
    for file in files {
        // A project folder or split project by the folder it is in.
        let file = if file.is_dir() { projects::dropped_project(&file, |_| false).unwrap_or(file) } else { file };
        // The folder this MCP server hosts is copied with the steps of its journal.
        if let Err(e) = s.files_current(&file) {
            out.push(json!({ "from": file.display().to_string(), "error": e }));
            continue;
        }
        let item = match project_copy::copy_into(&file, to, scope, name, &opts, &|p| s.plugins.reports_of(p)) {
            Ok(copied) => {
                s.warn_of(&file, copied.notes);
                with_left_out(json!({ "from": file.display().to_string(), "file": copied.path.display().to_string(), "scope": scope.key() }), &copied.left_out)
            }
            Err(e) => json!({ "from": file.display().to_string(), "error": e }),
        };
        out.push(item);
    }
    Ok(json!(out))
}

/// `answer` with the links of a project folder that did not come along (`left_out`), if any.
fn with_left_out(mut answer: Value, left_out: &[String]) -> Value {
    if !left_out.is_empty() {
        answer["left_out"] = json!(left_out);
    }
    answer
}

/// The archive of the project folder of the manifest `folder` with `prj` as its project, and the
/// links left out of it.
fn folder_archive(folder: &Path, prj: &openecraft_core::model::Project, opts: &ArchiveOptions, reports: archive::Reports) -> Result<(Vec<u8>, Vec<String>), String> {
    let folder = ProjectFolder::open(folder)?;
    let mut beside = folder.beside_project(opts)?;
    let left_out = std::mem::take(&mut beside.left_out);
    Ok((folder.archive_beside(prj, opts, reports, beside)?, left_out))
}

fn archive_project(s: &mut Session, a: &Args) -> Result<Value, String> {
    let opts = ArchiveOptions { comment: a.str("comment").unwrap_or_default().into(), date: today(), pdf: a.flag("pdf").then_some(openecraft_pdf::pdf::document_with), compact: a.flag("compact"), no_history: a.flag("no_history"), ..Default::default() };
    let scope = a.str("scope").map_or(Ok(project_copy::Scope::Full), project_copy::Scope::parse)?;
    let prj = s.project()?;
    let reports = s.plugins.reports_of(prj);
    let path = Path::new(a.req("path"));
    // A project folder is archived as the files of the folder.
    let (bytes, left_out) = match s.path.as_deref().filter(|p| layout::is_manifest(p) && p.is_file()) {
        Some(folder) => {
            let mut left_out = Vec::new();
            let bytes = project_copy::archive_scoped(prj, scope, &opts, reports, |opts, reports| {
                let (bytes, left) = folder_archive(folder, prj, opts, reports)?;
                left_out = left;
                Ok(bytes)
            })?;
            s.may_replace(path)?;
            write(path, &bytes)?;
            (bytes, left_out)
        }
        None if scope == project_copy::Scope::Full => {
            s.may_replace(path)?;
            (ArchiveStore::write(path, prj, &opts, reports)?, Vec::new())
        }
        None => {
            let bytes = project_copy::archive_scoped(prj, scope, &opts, reports, |opts, reports| archive::archive_with(prj, opts, reports))?;
            s.may_replace(path)?;
            write(path, &bytes)?;
            (bytes, Vec::new())
        }
    };
    let m = archive::manifest(&bytes)?;
    Ok(with_left_out(json!({ "path": path.display().to_string(), "bytes": bytes.len(), "scope": scope.key(), "files": m.files }), &left_out))
}

fn archive_info(_: &mut Session, a: &Args) -> Result<Value, String> {
    let bytes = read(Path::new(a.req("path")))?;
    let mut out = serde_json::to_value(archive::manifest(&bytes)?).unwrap_or_default();
    if let Some(folder) = a.str("folder") {
        let plan = restore::plan(&bytes, Path::new(folder))?;
        let items: Vec<Value> = plan.items.iter().map(|i| json!({ "name": i.name, "bytes": i.bytes, "change": i.change.key() })).collect();
        let counts: Map<String, Value> = restore::Change::ALL.into_iter().map(|c| (c.key().to_string(), json!(plan.count(c)))).collect();
        out["restore"] = json!({ "project_there": plan.there.as_ref().map(|p| p.display().to_string()), "refused": plan.refused, "counts": counts, "files": items, "messages": plan.notes });
    }
    Ok(out)
}

fn restore_archive(s: &mut Session, a: &Args) -> Result<Value, String> {
    let bytes = read(Path::new(a.req("path")))?;
    let folder = Path::new(a.req("folder"));
    let replace = a.flag("replace");
    if replace && folder.exists() {
        // An agent replaces no project; the one kept goes beside the folder.
        s.may_replace_other(folder)?;
        s.may_use(crate::mcp::resolve(folder).parent().unwrap_or(Path::new("")))?;
    }
    let done = restore::restore(&bytes, folder, replace)?;
    Ok(json!({ "path": done.path.display().to_string(), "kept": done.kept.map(|k| k.display().to_string()), "messages": done.messages }))
}

fn convert_project(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = Path::new(a.req("path"));
    let format = a.str("format");
    // A project folder converted in place is saved over next; any other source is only read.
    let in_place = layout::is_manifest(path) && matches!(format, None | Some(layout::EXT)) && a.str("output").is_none_or(|o| Path::new(o) == path);
    if in_place && s.hosted_elsewhere(path) {
        return Err(tr_fmt!("{} is open in another program: close it there or choose another place", path.display()));
    }
    // The folder this MCP server hosts is read with the steps of its journal.
    s.files_current(path)?;
    let projects::Read { project: prj, conversion: conv, archive: is_archive, journal, notes } = if in_place { projects::read_to_save(path)? } else { projects::peek(path)? };
    // What stayed in the journal was made on the files as they were: over the converted ones it would be made or count as made.
    if in_place && journal.live {
        return Err(tr_fmt!("{} is open in another program: close it there or choose another place", path.display()));
    }
    if in_place && !journal.errors.is_empty() {
        return Err(tr_fmt!("The operation journal cannot be read: {}", journal.errors.join("; ")));
    }
    s.warn_of(path, notes);
    if let Some(f) = format.filter(|f| !FORMATS.contains(f)) {
        return Err(tr_fmt!("Unknown format {}: give oec, oecproj, oecp or oecz", f));
    }
    let output = match (a.str("output"), format) {
        (Some(o), _) => PathBuf::from(o),
        // A split project gets a folder of its own, named like the file.
        (None, Some(INDEX_EXT)) if !is_split_index(path) => {
            let stem = path.file_stem().unwrap_or_default();
            let mut file = stem.to_owned();
            file.push(format!(".{INDEX_EXT}"));
            path.with_file_name(stem).join(file)
        }
        // A project folder too.
        (None, Some(layout::EXT)) if !layout::is_manifest(path) => {
            let stem = path.file_stem().unwrap_or_default();
            let mut file = stem.to_owned();
            file.push(format!(".{}", layout::EXT));
            path.with_file_name(stem).join(file)
        }
        (None, Some(f)) => path.with_extension(f),
        (None, None) if is_archive => path.with_extension("oec"),
        (None, None) => path.to_path_buf(),
    };
    // What is open here is what the output will hold, but for its format: only when the open file, unchanged, is written again.
    let known = crate::session::same_file(&output, path) && s.knows_file(path);
    // In place the same project is written again; another file is never written over by an agent.
    if !crate::session::same_file(&output, path) {
        s.may_replace_other(&output)?;
        // Nor by anybody who did not name it.
        if a.str("output").is_none() && output.exists() {
            return Err(openecraft_api::coded(openecraft_api::ErrorKind::NameConflict, tr_fmt!("{} exists already: give an output to write over it or to choose another file", output.display())));
        }
    }
    // The converted file may replace the original: keep that as a backup (an archive
    // only when it is written over in place).
    let over = crate::session::same_file(&output, path);
    if !is_archive || over {
        let kept = crate::session::backup_original(path, &conv);
        // Written elsewhere, the original stays as it is, also where no copy can be kept beside it.
        if over {
            kept?;
        }
        if openecraft_core::store::raises(conv.from, &prj) && over {
            openecraft_core::store::keep_original(path, conv.from).map_err(|e| crate::session::not_kept(path, &e))?;
        }
    }
    let mut left_out = Vec::new();
    let by_extension = || output.extension().and_then(|e| e.to_str()).map(str::to_lowercase).unwrap_or_default();
    match format.map(String::from).unwrap_or_else(by_extension).as_str() {
        INDEX_EXT => {
            FolderStore::create(&output, &prj)?;
        }
        // A project folder converted in place is saved over, keeping its project ID.
        layout::EXT if layout::is_manifest(path) && output == path => {
            // A conversion that writes the item files anew records them as revisions.
            let mut writer = s.new_writer();
            writer.set_origin(s.origin);
            writer.command = "convert_project".into();
            // As every write of replayed changes: the conflicts are kept before it, the lines go after it.
            let dir = path.parent().unwrap_or(Path::new(""));
            undecided::add(&openecraft_core::fsys::Native, dir, &journal.report.conflicts)?;
            let saved = ProjectFolderStore::save_to(&output, &prj, Some(&mut writer));
            writer.close();
            for note in writer.take_notes() {
                s.warn(note.message());
            }
            // Files another program changed meanwhile were kept: the lines stay, to be made over them.
            if saved?.foreign == 0 && !journal.segments.is_empty() {
                crate::session::drop_replayed(dir, &journal.segments, journal.seq);
            }
        }
        layout::EXT => {
            ProjectFolderStore::create(&output, &prj)?;
        }
        ARCHIVE_EXT => {
            let opts = ArchiveOptions { date: today(), ..Default::default() };
            let reports = openecraft_analysis::builtin_reports(&prj);
            if layout::is_manifest(path) {
                let bytes;
                (bytes, left_out) = folder_archive(path, &prj, &opts, reports)?;
                write(&output, &bytes)?
            } else {
                ArchiveStore::write(&output, &prj, &opts, reports)?;
            }
        }
        _ => write(&output, prj.checked_json()?.as_bytes())?,
    }
    // The open project read from that file no longer writes over an older format.
    s.converted_on_disk(&output, known);
    Ok(with_left_out(json!({ "from": conv.from.shown(), "to": prj.format.shown(), "steps": conv.steps, "output": output.display().to_string() }), &left_out))
}

fn reorganize_project(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.str("path").map(PathBuf::from).or_else(|| s.path.clone()).ok_or_else(|| tr("Name the project folder with path or open it first").to_string())?;
    if !layout::is_manifest(&path) {
        return Err(tr_fmt!("{} is no project folder (.oecproj)", path.display()));
    }
    // The copy goes beside the folder: an MCP server confined to a folder keeps it inside.
    s.may_use(crate::mcp::resolve(&path).parent().and_then(Path::parent).unwrap_or(Path::new("")))?;
    let open = s.path.as_deref().is_some_and(|p| crate::session::same_file(p, &path));
    // The folder this MCP server hosts gets the steps of its journal first: they are read and kept in the copy.
    s.files_current(&path)?;
    if open && s.unsaved() {
        return Err(tr("Save the open project first").into());
    }
    let (backup, saved, loaded) = layout::reorganize(&path)?;
    let check = openecraft_api::builtin::management::data_check(&loaded.project);
    // The open project is read again from the files as they are now.
    if open {
        s.open(&path.display().to_string())?;
    }
    Ok(json!({ "path": path.display().to_string(), "backup": backup.display().to_string(), "from": loaded.conversion.from.shown(), "to": loaded.project.file_format().shown(), "files_changed": saved.changed, "check": check }))
}

fn merge_project_file(s: &mut Session, a: &Args) -> Result<Value, String> {
    // One file is no project the gate of the sign-offs could judge. git calls the command line; an agent has the merge of a
    // branch, which is judged as a whole.
    if s.origin == openecraft_core::engine::Origin::Mcp {
        return Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, tr("An AI agent merges no single project file: use branch_merge, or a person merges with git").to_string()));
    }
    let (ours, name) = (Path::new(a.req("ours")), a.req("name"));
    let theirs = read(Path::new(a.req("theirs")))?;
    let ours_bytes = read(ours)?;
    if let Some((number, mine, other)) = merge::client_clash(name, &ours_bytes, &theirs) {
        return Err(tr_fmt!("Client number {} was taken by two working copies, of the computers {} and {}: abort the merge, run resolve_client_clash in a copy of one of those two branches and commit, then merge again (a merge, not a rebase: git pull --no-rebase)", number, mine, other));
    }
    let merged = merge::merge_file(name, &read(Path::new(a.req("base")))?, &ours_bytes, &theirs)?;
    write(ours, &merged.content)?;
    if merged.conflicts.is_empty() {
        Ok(json!({ "file": name, "conflicts": [] }))
    } else {
        Err(tr_fmt!("{}: {} conflicts, the values of this side were kept: {}", name, merged.conflicts.len(), merged.conflicts.join(", ")))
    }
}

fn setup_git(s: &mut Session, a: &Args) -> Result<Value, String> {
    let given = |name: &str| a.str(name).filter(|v| !v.trim().is_empty());
    let agent = s.origin == openecraft_core::engine::Origin::Mcp;
    let dir = match given("path").map(PathBuf::from).or_else(|| s.branch_manifest()?.parent().map(Path::to_path_buf)) {
        Some(dir) => dir,
        None if agent => return Err(tr("Name the folder: no project folder is open").into()),
        // The command line opens no project for this tool: the folder it is called in, as git does.
        None => std::env::current_dir().map_err(|e| openecraft_i18n::io_error(&e))?,
    };
    // git runs the program at every merge: only the user names another one than this.
    if given("program").is_some() && agent {
        return Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, tr("Only the command line names another program for git to run").to_string()));
    }
    in_work_tree(&dir)?;
    // The repository can lie around the folder or elsewhere (a linked worktree, a submodule): an MCP server confined to
    // a folder writes no settings outside it.
    if s.mcp_root.is_some() {
        let (found, common) = repository_git(&dir, &["rev-parse", "--git-common-dir"])?;
        if !found {
            return Err(tr_fmt!("git {} failed: {}", "rev-parse", common));
        }
        s.may_use(&crate::mcp::resolve(&crate::mcp::resolve(&dir).join(common).join("config")))?;
    }
    let workflow = a.flag("workflow").then(|| super::pull_request::write_workflow(&dir, s.mcp_root.as_deref())).transpose()?;
    let program = match given("program") {
        Some(path) => Program::named(path),
        None => Program::installed(&std::env::current_exe().map_err(|e| e.to_string())?),
    };
    let Settings { set, replaced } = register_settings(&dir, &program)?;
    let hook = hook_json(register_post_merge(&dir, &program)?);
    let values = |settings: Vec<(&str, String)>| settings.into_iter().map(|(key, value)| (key.to_string(), value.into())).collect::<Map<String, Value>>();
    let mut out = json!({ "folder": dir.display().to_string(), "set": values(set), "hook": hook });
    // What the user had set before, to put it back by hand.
    if !replaced.is_empty() {
        out["replaced"] = values(replaced).into();
    }
    if let Some(workflow) = workflow {
        out["workflow"] = workflow;
    }
    Ok(out)
}

/// What became of the hook `post-merge`, as `setup_git` answers it.
fn hook_json(hook: Hook) -> Value {
    let note = match hook.state {
        HookState::Written => return json!({ "file": hook.file, "written": true }),
        HookState::Kept { calls: true } => None,
        HookState::Kept { calls: false } => Some(tr("The repository has a hook post-merge of its own, which was kept: add the line in call to it, so that every merge is checked")),
        HookState::Outside => Some(tr("git takes the hooks of this repository from a folder outside it (core.hooksPath), where nothing is written: add the line in call to the hook post-merge there, so that every merge is checked")),
    };
    let mut out = json!({ "file": hook.file, "written": false, "call": hook.call });
    if let Some(note) = note {
        out["note"] = note.into();
    }
    out
}

fn resolve_client_clash(s: &mut Session, a: &Args) -> Result<Value, String> {
    resolve_clash_with(s, a.str("theirs").unwrap_or("@{upstream}"), &this_computer()?)
}

/// [`resolve_client_clash`] of the open project folder or split project with the revision
/// `rev` of its git repository, as the working copy of `computer`.
pub(crate) fn resolve_clash_with(s: &mut Session, rev: &str, computer: &working_copy::Computer) -> Result<Value, String> {
    let entry = s.path.clone().ok_or_else(|| tr("The project is not a project folder or split project"))?;
    let args = renumber_args(&entry, rev, computer)?;
    let command = s.plugins.command("renumber_working_copy").cloned().ok_or_else(|| tr("The plugin Project management is switched off").to_string())?;
    s.run_command(&command, args.as_object().unwrap_or(&serde_json::Map::new()))
}

fn extract_subproject(s: &mut Session, a: &Args) -> Result<Value, String> {
    let prj = s.project()?;
    let pages = subproject::select_pages(prj, &page_list(a), a.str("structure").unwrap_or_default())?;
    let mut edited = prj.clone();
    let sub = subproject::extract(&mut edited, a.req("name"), a.str("description").unwrap_or_default(), &pages, &today())?;
    let path = Path::new(a.req("path"));
    s.may_replace(path)?;
    let json = sub.checked_json()?;
    // The step first: a refused one (a protected page) writes no file. A file that cannot be written fails the tool,
    // which takes the step back (`tools::call`).
    s.edit_typed("extract_subproject", |_| Ok((edited, ())))?;
    write(path, json.as_bytes())?;
    Ok(json!({ "path": path.display().to_string(), "pages": sub.pages.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), "devices": sub.devices.len() }))
}

fn insert_subproject(s: &mut Session, a: &Args) -> Result<Value, String> {
    let sub = s.read_project(Path::new(a.req("path")))?;
    let r = super::edit_copy(s, "insert_subproject", |prj| subproject::insert(prj, &sub, &today()))?;
    Ok(json!({ "name": r.name, "pages_removed": r.pages_removed, "pages_inserted": r.pages_inserted, "devices": r.devices, "parts": r.parts, "renumbered": r.renumbered }))
}

/// Gives the devices of `prj` the new tags of `map` (`old=new`, separated by commas), all at once,
/// so that two devices can change places.
fn map_tags(prj: &mut openecraft_core::model::Project, map: &str) -> Result<(), String> {
    let tags = openecraft_core::structure::device_tags(prj);
    let mut pairs: Vec<(String, String)> = Vec::new();
    for item in map.split(',').map(str::trim).filter(|x| !x.is_empty()) {
        // A tag can hold `=` itself (`=A1-K1==A2-K1`): the pair is the one whose old tag is a device.
        let splits: Vec<(&str, &str)> = item.match_indices('=').map(|(at, _)| (item[..at].trim(), item[at + 1..].trim())).filter(|(old, new)| !old.is_empty() && !new.is_empty()).collect();
        let pair = splits.iter().find(|(old, _)| tags.contains(*old)).or(splits.first());
        let (old, new) = *pair.ok_or_else(|| tr_fmt!("{} is no pair of tags (old=new)", item))?;
        openecraft_core::ops::check_tag(new)?;
        pairs.push((old.into(), new.into()));
    }
    for (i, (old, new)) in pairs.iter().enumerate() {
        if !tags.contains(old) {
            return Err(tr_fmt!("No device {}", old));
        }
        let taken = tags.contains(new) && !pairs.iter().any(|(from, _)| from == new);
        if taken || pairs[..i].iter().any(|(from, to)| from == old || to == new) {
            return Err(tr_fmt!("Device {} already exists", new));
        }
    }
    for (i, (old, _)) in pairs.iter().enumerate() {
        openecraft_core::ops::rename_device(prj, old, &format!("{old}~{i}"));
    }
    for (i, (old, new)) in pairs.iter().enumerate() {
        openecraft_core::ops::rename_device(prj, &format!("{old}~{i}"), new);
    }
    Ok(())
}

fn copy_pages_from_project(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = Path::new(a.req("path"));
    let mut from = s.read_project(path)?;
    // By the tags the devices have in the file, before they are mapped.
    let section = match a.str("working_section").map(str::trim).filter(|n| !n.is_empty()) {
        Some(name) => {
            let members = working_sections::members(&from, working_sections::find(&from, name)?)?;
            Some(members.pages(&from).into_iter().map(|i| from.pages[i].id).collect::<Vec<_>>())
        }
        None => None,
    };
    map_tags(&mut from, a.str("tag_map").unwrap_or_default())?;
    if a.flag("without_parts") {
        from.devices.values_mut().for_each(|d| d.parts.clear());
        from.cables.iter_mut().for_each(|c| c.part.clear());
    }
    // Pages chosen by structure leave those of the panel layout and of buildings out; a
    // page named so is refused by copy_pages.
    let kept = |id: &u64| section.as_ref().is_none_or(|ids| ids.contains(id));
    let (names, structure) = (page_list(a), a.str("structure").map(str::trim).unwrap_or_default());
    let mut named = subproject::select_pages(&from, &names, "")?;
    let mut by_filter = subproject::select_pages(&from, &[], structure)?;
    by_filter.retain(kept);
    if let (true, Some(ids)) = (names.is_empty() && structure.is_empty(), &section) {
        by_filter.clone_from(ids);
    }
    // A page named outside the working section is told of, not left out silently.
    let outside = from.pages.iter().filter(|p| named.contains(&p.id) && !kept(&p.id));
    let mut skipped: Vec<String> = outside.map(|p| p.name.clone()).collect();
    named.retain(kept);
    let mut pages = named.clone();
    for id in by_filter {
        let Some(pg) = from.pages.iter().find(|p| p.id == id) else { continue };
        if named.contains(&id) {
            continue;
        }
        if transfer::copies(pg.kind) {
            pages.push(id);
        } else {
            skipped.push(pg.name.clone());
        }
    }
    pages.sort_by_key(|id| from.pages.iter().position(|p| p.id == *id));
    let prj = s.project()?;
    let at = match a.str("after").map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => openecraft_core::structure::find_page(prj, n)?.ok_or_else(|| tr_fmt!("No page {}", n))? + 1,
        None => prj.pages.len(),
    };
    let chosen: Vec<usize> = pages.iter().filter_map(|id| from.pages.iter().position(|p| p.id == *id)).collect();
    let start = if a.flag("fit_structure") { transfer::Adapt::fitting(&from, &chosen, prj) } else { Default::default() };
    let adapt = adapt::adapt_of(&from, &chosen, a, start)?;
    let (source, target) = (openecraft_core::ref_drawing::base_folder(path), s.path.as_deref().and_then(openecraft_core::ref_drawing::base_folder));
    let folders = transfer::Folders { from: source.as_deref(), to: target.as_deref() };
    let r = super::edit_copy(s, "copy_pages_from_project", |prj| transfer::copy_pages_adapted(&from, &chosen, prj, at, Some(folders), &adapt))?;
    let prj = s.project()?;
    let names: Vec<String> = r.pages.iter().filter_map(|id| prj.pages.iter().find(|p| p.id == *id)).map(|p| p.name.clone()).collect();
    let renamed: Vec<Value> = r.renamed.iter().map(|(from, to)| json!({ "from": from, "to": to })).collect();
    Ok(json!({ "pages": names, "skipped": skipped, "objects": r.objects.len(), "renamed": renamed, "unlinked_reference_drawings": r.unlinked, "unconditioned_options": r.unconditioned, "copied_definitions": { "macros": r.macros, "symbols": r.symbols, "parts": r.parts, "frames": r.frames, "title_blocks": r.title_blocks, "schemes": r.schemes, "report_definitions": r.report_defs, "page_types": r.page_types, "layers": r.layers, "line_types": r.line_types, "connection_classes": r.connection_classes, "options": r.options, "networks": r.networks, "properties": r.properties } }))
}

#[cfg(test)]
mod tests;
