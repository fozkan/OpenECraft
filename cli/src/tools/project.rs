//! Project tools: files, project properties, undo / redo.

use super::{edit_copy, optional, param, Args, Kind, Param, Tool};
use crate::session::{Session, Upgrade};
use openecraft_core::model::*;
use openecraft_core::sample;
use openecraft_api::output::{BATCH, PROJECT_INFO, REDO, RUN_CODE, SET_PROJECT_INFO, UNDO};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

const DISCARD: Param = optional("discard", Kind::Bool, tr_const!("Discard unsaved changes of the open project"));
pub(super) const UPGRADE: Param = optional("upgrade", Kind::Bool, tr_const!("Upgrade a project of an older file format to the current one; the original is kept as <file>.format<N>.bak; older versions of OpenECraft, also those of colleagues, cannot open the upgraded project"));

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "new_project",
        help: tr_const!("Creates a new project (optionally the demo project) and saves it if a path is given"),
        params: &[
            optional("path", Kind::Str, tr_const!("File to save the project to (.oec; .oecproj: a project folder; .oecp: a split project in the folder of the file)")),
            optional("name", Kind::Str, tr_const!("Project name")),
            optional("creator", Kind::Str, tr_const!("Who creates the project (Created by)")),
            optional("date", Kind::Str, tr_const!("Date of the project")),
            optional("demo", Kind::Bool, tr_const!("Start from the demo project")),
            optional("example", Kind::Str, tr_const!("Start from an example project (names: list_examples)")),
            optional("template", Kind::Str, tr_const!("Start from a project template (list_project_templates: the bundled ones such as Machine or Motor starter direct on line, and those of the templates folder) or a template file")),
            optional("values", Kind::Object, tr_const!("Values of the parameters of the template (name: value, e.g. POWER_KW: 7.5); the others keep their default")),
            optional("wizard", Kind::Object, tr_const!("Start from the project wizard for meter cabinets with these answers (see plan_meter_cabinet)")),
            optional("edit", Kind::Bool, tr_const!("Open the template itself to change it: placeholders, parameters and page conditions stay (save_project_template saves it)")),
            optional("overwrite", Kind::Bool, tr_const!("Replace the file at path if it exists")),
            DISCARD,
        ],
        needs_project: false,
        run: new_project,
    },
    Tool {
        name: "list_examples",
        help: tr_const!("Lists the example projects, from a first circuit to a whole plant, with the features each one shows"),
        params: &[],
        needs_project: false,
        run: list_examples,
    },
    Tool {
        name: "open_project",
        help: tr_const!("Opens a project file or archive (one of an older file format is saved only with upgrade)"),
        params: &[param("path", Kind::Str, tr_const!("Project file (.oec), project folder (.oecproj), index of a split project (.oecp) or archive (.oecz)")), DISCARD, UPGRADE],
        needs_project: false,
        run: open_project,
    },
    Tool {
        name: "open_shared_project",
        help: tr_const!("Opens a project of the project server (--project-server, OPENECRAFT_PROJECT_SERVER) with the rights the server grants on it; changes are not sent back, save_project with a path writes a copy"),
        params: &[param("name", Kind::Str, tr_const!("Name of the project on the project server")), DISCARD],
        needs_project: false,
        run: open_shared_project,
    },
    Tool {
        name: "import_project",
        help: tr_const!("Opens the project file of another program, e.g. of Elektroplanung (.epr), as a new project; it has no file until save_project gets a path"),
        params: &[
            param("path", Kind::Str, tr_const!("File of the other program, e.g. a project of Elektroplanung (.epr)")),
            optional("importer", Kind::Str, tr_const!("Name of the importer (default: chosen by the extension)")),
            optional("options", Kind::Str, tr_const!("Parameters of the importer as name=value, separated by commas, e.g. fit=true")),
            optional("inspect", Kind::Bool, tr_const!("Imports nothing: says what to know before the import (e.g. how many sheets do not fit their page) and which parameters the importer has")),
            DISCARD,
        ],
        needs_project: false,
        run: import_project,
    },
    Tool {
        name: "import_into",
        help: tr_const!("Imports a file of another system into the open project, e.g. a device list: matches its records to the objects by their foreign key, else by device tag, and lists what would be added and changed; with dry_run false it makes the change as one undo step and records the foreign keys of the new devices"),
        params: &[
            param("path", Kind::Str, tr_const!("File of the other system, e.g. a device list (.csv)")),
            optional("merger", Kind::Str, tr_const!("Name of the import: device_list, or a connector such as erp, pdm, plm, ecad or mcad (default: chosen by the extension, needed when several connectors share it)")),
            optional("options", Kind::Str, tr_const!("Parameters of the import as name=value, separated by commas, e.g. system=erp")),
            optional("dry_run", Kind::Bool, tr_const!("Only list what the import would change (default: true)")),
            optional("overwrite", Kind::Bool, tr_const!("Also take over values changed on both sides since the last export")),
            optional("only", Kind::Str, tr_const!("Imports only the rows of these keys (device tags, part numbers, pages), separated by commas (default: all but deletions; a device is deleted only when its tag is named here)")),
            optional("scheme", Kind::Str, tr_const!("Import scheme of the project, else of its master library, that says which columns hold the tag, the ID and the fields (list_import_schemes); empty: none. Left out: that of the workflow bundle the project uses")),
        ],
        needs_project: true,
        run: import_into,
    },
    Tool {
        name: "save_project",
        help: tr_const!("Saves the project to its file or to a new path"),
        params: &[optional("path", Kind::Str, tr_const!("New file name (save as)")), optional("upgrade", Kind::Bool, tr_const!("Agree that a project of an older file format is written over in the current one; the original is kept beside it; older versions of OpenECraft, also those of colleagues, cannot open the upgraded project")), optional("overwrite_changed", Kind::Bool, tr_const!("Write over a project file (.oec) although another program changed it after it was opened here; what that program had written is kept beside it as <file>.replaced-<n>"))],
        needs_project: true,
        run: save_project,
    },
    Tool {
        name: "new_project_id",
        help: tr_const!("Gives the open project folder a new project ID, e.g. a folder copied by hand that is to be a project of its own; the project stays as it is"),
        params: &[optional("keep", Kind::Bool, tr_const!("Keeps the ID instead: opening the folder copied by hand no longer says it is a copy"))],
        needs_project: true,
        run: new_project_id,
    },
    Tool { name: PROJECT_INFO.name, help: PROJECT_INFO.help, params: PROJECT_INFO.params, needs_project: true, run: project_info },
    Tool { name: SET_PROJECT_INFO.name, help: SET_PROJECT_INFO.help, params: SET_PROJECT_INFO.params, needs_project: true, run: set_project_info },
    Tool {
        name: "replay_conflicts",
        help: tr_const!("Lists the changes of the operation journal that opening the project folder replayed over files changed meanwhile (a git pull, another program) and that conflict with them, per object and property: the files' value, which the project kept, the journal's value and whether it can be taken (take_replayed)"),
        params: &[],
        needs_project: true,
        run: replay_conflicts,
    },
    Tool {
        name: "take_replayed",
        help: tr_const!("Decides the conflicts of the replay of the operation journal (replay_conflicts): the ones picked take the journal's value as one step that can be undone, the others keep the files' value. A change of a released page cannot be taken before the next revision is started, and waits on when others are taken"),
        params: &[optional("take", Kind::Str, tr_const!("Indices of the conflicts that take the journal's value, separated by ','; none: all keep the files' value")).no_file()],
        needs_project: true,
        run: take_replayed,
    },
    Tool { name: UNDO.name, help: UNDO.help, params: UNDO.params, needs_project: true, run: undo },
    Tool { name: REDO.name, help: REDO.help, params: REDO.params, needs_project: true, run: redo },
    Tool { name: BATCH.name, help: BATCH.help, params: BATCH_PARAMS, needs_project: true, run: batch },
    Tool { name: RUN_CODE.name, help: RUN_CODE.help, params: RUN_CODE.params, needs_project: true, run: run_code },
];

fn ensure_unsaved_ok(s: &Session, a: &Args) -> Result<(), String> {
    if s.unsaved() && !a.flag("discard") {
        return Err(tr("The open project has unsaved changes: save it first or pass discard").to_string());
    }
    Ok(())
}

/// `project_info`: the project (`openecraft_api::output::project_json`, shared with the
/// editor) with its file and undo history.
fn summary(s: &mut Session) -> Result<Value, String> {
    let an = s.checked()?;
    let mut out = openecraft_api::output::project_json(s.project()?, &an.issues);
    out.insert("file".into(), json!(s.path.as_ref().map(|p| p.display().to_string())));
    out.insert("unsaved".into(), json!(s.unsaved()));
    out.insert("can_undo".into(), json!(s.can_undo()));
    out.insert("can_redo".into(), json!(s.can_redo()));
    Ok(Value::Object(out))
}

fn new_project(s: &mut Session, a: &Args) -> Result<Value, String> {
    ensure_unsaved_ok(s, a)?;
    if let Some(path) = a.str("path").filter(|p| std::path::Path::new(p).exists() && !a.flag("overwrite")) {
        return Err(tr_fmt!("{} exists already: pass overwrite to replace it", path));
    }
    if let Some(path) = a.str("path") {
        // With the extension it gets below.
        s.may_replace_other(std::path::Path::new(&new_file(path)))?;
    }
    let mut prj = if a.flag("demo") {
        sample::demo_project()
    } else if let Some(key) = a.str("example") {
        sample::example(key).ok_or_else(|| tr_fmt!("Unknown example {}: see list_examples", key))?
    } else if let Some(answers) = a.value("wizard") {
        let w: openecraft_core::project_wizard::Wizard = serde_json::from_value(answers.clone()).map_err(|e| tr_fmt!("Not valid answers of the wizard: {}", e))?;
        w.check().map_err(|name| openecraft_api::builtin::common::too_large(name, answers.get(name)))?;
        openecraft_core::project_wizard::build(&w, &openecraft_core::project_wizard::catalog())?
    } else if let Some(t) = a.str("template") {
        let template = super::templates::find(s, t)?;
        if a.flag("edit") {
            openecraft_core::project_templates::from_template(&template, "", "")
        } else {
            openecraft_core::project_templates::instantiate(&template, a.str("name").unwrap_or_default(), &super::today(), &super::templates::given(a))?
        }
    } else {
        Project::new_with_id()
    };
    // A template opened to be edited keeps its own creator: no one signs it.
    if !(a.str("template").is_some() && a.flag("edit")) {
        openecraft_api::sign_new_project(&mut prj);
    }
    if let Some(name) = a.str("name") {
        prj.info.name = name.into();
    }
    // Empty values, as MCP clients send for those not given, keep the template's.
    if let Some(creator) = a.str("creator").filter(|v| !v.trim().is_empty()) {
        prj.info.creator = creator.into();
    }
    if let Some(date) = a.str("date").filter(|v| !v.trim().is_empty()) {
        prj.info.date = date.into();
    }
    s.replace(prj, None);
    if let Some(path) = a.str("path") {
        s.save(Some(&new_file(path)))?;
    }
    summary(s)
}

/// The file of a new project named `path`: a project folder unless the name asks for a file (a project extension or `.json`);
/// a dot in a name is no extension.
fn new_file(path: &str) -> String {
    if path.to_lowercase().ends_with(".json") { path.to_string() } else { openecraft_core::projects::with_ext(path, openecraft_core::store::layout::EXT) }
}

fn list_examples(_: &mut Session, _: &Args) -> Result<Value, String> {
    let list: Vec<Value> = sample::EXAMPLES
        .iter()
        .map(|e| json!({ "name": e.key, "level": e.level, "title": tr(e.title), "description": tr(e.description) }))
        .collect();
    Ok(json!(list))
}

fn open_project(s: &mut Session, a: &Args) -> Result<Value, String> {
    ensure_unsaved_ok(s, a)?;
    let conv = s.open_as(a.req("path"), if a.flag("upgrade") { Upgrade::Agreed } else { Upgrade::Ask })?;
    let mut out = summary(s)?;
    out["format"] = conv.from.shown();
    if let Some(note) = conv.message() {
        out["conversion"] = json!(note);
    }
    // Changes to a project of an older format stay in memory until the user agrees.
    if let Some(note) = s.not_written() {
        out["not_written"] = json!(note);
    }
    if !s.replay_conflicts().is_empty() {
        out["replay_conflicts"] = json!(s.replay_conflicts().len());
    }
    add_changed(s, &mut out)?;
    add_copy(s, &mut out);
    // Not asked here: the command that takes the sizes over is named.
    if !openecraft_core::text_sizes::is_iso(s.project()?) {
        out["text_heights"] = json!(tr("This project is from before text sizes were heights of the capitals (ISO 3098): its texts print about 11 % larger. upgrade_text_heights --mode scale keeps their printed height, scale_round rounds it to 0.1 mm, keep leaves the numbers"));
    }
    Ok(out)
}

fn open_shared_project(s: &mut Session, a: &Args) -> Result<Value, String> {
    ensure_unsaved_ok(s, a)?;
    s.open_shared(a.req("name"))?;
    summary(s)
}

/// A project folder that looks like a copy made by hand of another one (`copy_of`, the
/// manifest of the other), added to an answer with what to do about it (`copy_note`);
/// an answer that is no object gets it on stderr. An MCP server confined to a folder
/// does not name another folder outside it.
pub(crate) fn add_copy(s: &Session, out: &mut Value) {
    let Some(of) = s.copy_of() else { return };
    let found = copy_answer(std::path::Path::new(of), s.mcp_root.as_deref());
    match out {
        Value::Object(map) => map.extend(found),
        _ => eprintln!("{}", Value::Object(found)),
    }
}

/// What [`add_copy`] adds for a copy of the folder of the manifest `of`, by an MCP server
/// confined to `root` if it is.
fn copy_answer(of: &std::path::Path, root: Option<&std::path::Path>) -> serde_json::Map<String, Value> {
    let visible = root.is_none_or(|root| crate::mcp::resolve(of).starts_with(crate::mcp::resolve(root)));
    let shown = openecraft_core::fsys::display_path(of);
    let note = match visible {
        true => tr_fmt!("This project folder looks like a copy of {}: new_project_id gives it a project ID of its own, new_project_id --keep keeps the ID", shown),
        false => tr("This project folder looks like a copy of another folder on this computer: new_project_id gives it a project ID of its own, new_project_id --keep keeps the ID").to_string(),
    };
    let mut found = serde_json::Map::new();
    if visible {
        found.insert("copy_of".into(), json!(shown));
    }
    found.insert("copy_note".into(), json!(note));
    found
}

/// Files of a project folder changed since this app last wrote it (a merge, a pull), as
/// the session read them: added to an answer (`changed_files`) with the data check of
/// `check_project_data` (`data_check`, read only: nothing is written into the folder).
/// An answer that is no object gets them on stderr.
pub(crate) fn add_changed(s: &Session, out: &mut Value) -> Result<(), String> {
    if s.changed.is_empty() {
        return Ok(());
    }
    let check = openecraft_api::builtin::management::data_check(s.project()?);
    match out {
        Value::Object(map) => {
            map.insert("changed_files".into(), json!(s.changed));
            map.insert("data_check".into(), check);
        }
        _ => eprintln!("{}", json!({ "changed_files": s.changed, "data_check": check })),
    }
    Ok(())
}

fn import_project(s: &mut Session, a: &Args) -> Result<Value, String> {
    let inspect = a.flag("inspect");
    if !inspect {
        ensure_unsaved_ok(s, a)?;
    }
    let path = a.req("path");
    // What can be imported, for the answer to a file or a name no importer knows.
    let known = || s.plugins.importers().map(|i| format!("{} (.{})", i.name, i.extensions.join(", ."))).collect::<Vec<_>>().join("; ");
    let importer = match a.str("importer") {
        Some(name) => s.plugins.importer(name).ok_or_else(|| tr_fmt!("No importer named {} (importers: {})", name, known()))?,
        None => s.plugins.importer_for(path).ok_or_else(|| tr_fmt!("No importer reads {} (importers: {})", path, known()))?,
    }
    .clone();
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, e))?;
    if inspect {
        let parameters: Vec<Value> = importer.asked().iter().map(|p| json!({ "name": p.name, "help": openecraft_api::params::text(&p.help) })).collect();
        return Ok(json!({ "importer": importer.name, "notes": importer.notes_of(&bytes)?, "parameters": parameters }));
    }
    let asked = importer.asked();
    let mut options = serde_json::Map::new();
    for (k, v) in super::output::split_options(a.str("options").unwrap_or_default())? {
        let p = asked.iter().find(|p| p.name == k).ok_or_else(|| tr_fmt!("Unknown parameter: {}", k))?;
        let value = p.kind.parse(&v).ok_or_else(|| tr_fmt!("Parameter {} has the wrong type", k))?;
        options.insert(k, value);
    }
    let (makers, unread) = s.manufacturers()?;
    let got = importer.import(&bytes, options, &makers)?;
    s.replace(got.project, None);
    let mut out = summary(s)?;
    out["importer"] = json!(importer.name);
    out["not_imported"] = json!(got.left_out);
    if let Some(error) = unread {
        out["manufacturers_error"] = json!(error);
    }
    Ok(out)
}

fn import_into(s: &mut Session, a: &Args) -> Result<Value, String> {
    use openecraft_api::Merge;
    use openecraft_core::analysis::Analysis;
    use openecraft_core::interchange::{self, Action};
    let path = a.req("path");
    let known = || s.plugins.mergers().map(|m| format!("{} (.{})", m.name, m.extensions.join(", ."))).collect::<Vec<_>>().join("; ");
    let merger = match a.str("merger") {
        Some(name) => s.plugins.merger(name).ok_or_else(|| tr_fmt!("No import named {} (imports: {})", name, known()))?,
        None => s.plugins.merger_for(path).ok_or_else(|| {
            let several: Vec<&str> = s.plugins.mergers_for(path).iter().map(|m| m.name.as_str()).collect();
            if several.is_empty() {
                tr_fmt!("No import reads {} (imports: {})", path, known())
            } else {
                tr_fmt!("Several imports read {}: name one as merger ({})", path, several.join(", "))
            }
        })?,
    }
    .clone();
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, e))?;
    let mut options = serde_json::Map::new();
    for (k, v) in super::output::split_options(a.str("options").unwrap_or_default())? {
        let p = merger.params.iter().find(|p| p.name == k).ok_or_else(|| tr_fmt!("Unknown parameter: {}", k))?;
        let value = p.kind.parse(&v).ok_or_else(|| tr_fmt!("Parameter {} has the wrong type", k))?;
        options.insert(k, value);
    }
    let options = openecraft_api::Args(&options);
    // Without one named, the scheme the project uses; an empty name: none.
    let used = match (a.str("scheme"), &merger.run) {
        (None, Merge::Records(_)) => s.project()?.scheme_in_use("import_scheme"),
        _ => None,
    };
    let scheme = a.str("scheme").or(used.as_deref()).map(str::trim).filter(|n| !n.is_empty());
    // Only a merger that compares the file itself reads the analysis.
    let an = match merger.run {
        Merge::Records(_) => Analysis::default(),
        Merge::Own { .. } => s.analysis()?,
    };
    let prj = s.project()?;
    let mut proposal = match &merger.run {
        Merge::Records(read) => {
            let incoming = read(&bytes, &options)?;
            // One the project lacks is read from its company library.
            if scheme.is_some_and(|n| interchange::scheme(prj, n).is_err()) {
                s.may_use_master()?;
            }
            let scheme = scheme.map(|n| openecraft_api::builtin::integration::import_scheme(&openecraft_core::fsys::Native, prj, n)).transpose()?;
            interchange::propose_with(prj, &incoming, scheme.as_ref())?
        }
        Merge::Own { .. } if scheme.is_some() => return Err(tr_fmt!("The import {} takes no import scheme", merger.name)),
        Merge::Own { propose, .. } => propose(prj, &an, &bytes, &options)?,
    };
    // A deletion only when its tag is named.
    let chosen = match a.str("only") {
        Some(only) => only.split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect(),
        None => proposal.rows.iter().filter(|r| r.action != Action::Delete).map(|r| r.key.clone()).collect(),
    };
    let mut apply = proposal.only(&chosen);
    if a.str("only").is_some() {
        proposal = apply.clone();
    }
    if a.flag("overwrite") {
        apply.overwrite_conflicts();
    }
    let dry_run = a.value("dry_run").and_then(Value::as_bool).unwrap_or(true);
    let applied = !dry_run && apply.changes_anything();
    if applied {
        edit_copy(s, "import_into", |prj| match &merger.run {
            Merge::Records(_) => {
                interchange::apply(prj, &apply);
                Ok(())
            }
            Merge::Own { apply: run, .. } => run(prj, &an, &apply, &options),
        })?;
    }
    Ok(json!({
        "merger": merger.name,
        "system": proposal.system,
        "applied": applied,
        "added": proposal.count(Action::Add),
        "changed": proposal.count(Action::Change),
        "unchanged": proposal.count(Action::Unchanged),
        "ambiguous": proposal.count(Action::Ambiguous),
        "conflicts": proposal.conflicts(),
        "not_in_file": proposal.count(Action::Missing),
        "to_delete": proposal.count(Action::Delete),
        "deleted": if applied { apply.count(Action::Delete) } else { 0 },
        "scheme": proposal.scheme,
        "columns": proposal.columns,
        "rows": proposal.rows,
        "ignored_fields": proposal.ignored,
        "not_imported": proposal.left_out,
        "notes": proposal.notes,
    }))
}

fn save_project(s: &mut Session, a: &Args) -> Result<Value, String> {
    if a.flag("upgrade") {
        s.agree_upgrade();
    }
    // Another file than its own is a copy that leaves the project.
    if a.str("path").is_some_and(|p| s.path.as_deref() != Some(std::path::Path::new(p))) {
        s.plugins.may_export()?;
    }
    let before = s.overwrite_changed;
    s.overwrite_changed |= a.flag("overwrite_changed");
    let saved = s.save(a.str("path"));
    s.overwrite_changed = before;
    let path = saved?;
    let mut out = json!({ "path": path.display().to_string() });
    // Files another program changed meanwhile were kept and read in.
    add_changed(s, &mut out)?;
    Ok(out)
}

fn new_project_id(s: &mut Session, a: &Args) -> Result<Value, String> {
    if a.flag("keep") {
        // False for a folder that was not told as a copy: nothing was recorded.
        return Ok(json!({ "kept": s.keep_project_id()? }));
    }
    let id = s.new_project_id()?;
    Ok(json!({ "project_id": id }))
}

fn project_info(s: &mut Session, _: &Args) -> Result<Value, String> {
    summary(s)
}

fn set_project_info(s: &mut Session, a: &Args) -> Result<Value, String> {
    let logo = match a.str("logo") {
        Some("") => Some(None),
        Some(path) => Some(Some(super::sheets::read_picture(path)?)),
        None => None,
    };
    edit_copy(s, "set_project_info", |prj| openecraft_api::output::set_project_info(prj, a, logo))?;
    summary(s)
}

/// The conflicts of the replay of the operation journal on opening, as rows ([`openecraft_session::conflicts`]).
fn replay_conflicts(s: &mut Session, _: &Args) -> Result<Value, String> {
    let rows = openecraft_session::conflicts::rows(s.project()?, s.replay_conflicts());
    let rows: Vec<Value> = rows
        .into_iter()
        .map(|r| json!({ "index": r.index, "seq": r.seq, "object": r.subject, "property": r.property, "files": r.files, "journal": r.journal, "takes": r.takes }))
        .collect();
    let mut out = json!({ "conflicts": rows });
    if s.follows_host() {
        out["note"] = json!(tr("Another program has the project open and keeps its conflicts: list and decide them there"));
    }
    Ok(out)
}

fn take_replayed(s: &mut Session, a: &Args) -> Result<Value, String> {
    // The conflicts are the project's and wait with it.
    super::branches::on_project(s)?;
    let picked = a
        .str("take")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| t.parse::<usize>().map_err(|_| tr_fmt!("There is no conflict {}", t)))
        .collect::<Result<std::collections::BTreeSet<_>, _>>()?;
    let picked: Vec<usize> = picked.into_iter().collect();
    let all = s.replay_conflicts().len();
    s.take_replayed(&picked)?;
    let waiting = s.replay_conflicts().len();
    let mut out = json!({ "taken": picked.len(), "kept": all - picked.len() - waiting });
    // Of a released page, or a person's where an agent asks.
    if waiting > 0 {
        out["waiting"] = json!(waiting);
    }
    Ok(out)
}

fn undo(s: &mut Session, a: &Args) -> Result<Value, String> {
    let done = if a.flag("rest") { s.undo_rest()? } else { s.undo()? };
    Ok(json!({ "undone": done, "can_undo": s.can_undo(), "can_redo": s.can_redo() }))
}

fn redo(s: &mut Session, _: &Args) -> Result<Value, String> {
    let done = s.redo()?;
    Ok(json!({ "redone": done, "can_undo": s.can_undo(), "can_redo": s.can_redo() }))
}

/// Those of [`BATCH`], and the file a front end with files can take the steps from.
const BATCH_PARAMS: &[Param] = &[
    optional("steps", Kind::List, tr_const!("The commands in their order: [{\"command\": \"set_page\", \"args\": {\"page\": \"1\", \"description\": \"Power\"}}, …]")),
    optional("script", Kind::Str, tr_const!("Script file with the steps as JSON: a list of steps or an object with steps")),
    optional("dry_run", Kind::Bool, tr_const!("Change nothing: run the commands on a copy and answer with the changes they would make to each object")),
];

fn batch(s: &mut Session, a: &Args) -> Result<Value, String> {
    let mut args = a.0.clone();
    args.insert("steps".into(), Value::Array(super::management::listed_steps(a)?));
    // The steps of a file are looked at like those of the call.
    if a.str("script").is_some_and(|f| !f.trim().is_empty()) {
        if let Some(limits) = s.mcp_limits() {
            crate::mcp::confine_files(s, &limits, BATCH.name, &mut args)?;
        }
        crate::mcp::check_step(s, BATCH.name, &args)?;
    }
    let batch = openecraft_api::output::batch_steps(&s.plugins, s.project().ok(), &args)?;
    if a.flag("dry_run") {
        return openecraft_api::output::preview_batch(&s.plugins, s.project()?, &batch, s.origin, s.is_folder());
    }
    s.run_batch(&batch).map(openecraft_api::output::batch_json)
}

fn run_code(s: &mut Session, a: &Args) -> Result<Value, String> {
    s.run_code(a.req("code"), a.flag("dry_run"))
}

#[cfg(test)]
mod tests;
