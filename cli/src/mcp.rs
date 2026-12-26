//! Model Context Protocol server of the command line: JSON-RPC 2.0, one message per
//! line on stdin / stdout (`openecraft_assistant::mcp`, shared with the editor). Offers
//! the core tools of [`crate::tools`] for schematics and reaches the others through
//! `find_tools`, `describe_tool` and `call_tool` (all of them with
//! `OPENECRAFT_MCP_TOOLS=*`); the session (open project, undo history, parts server)
//! lives as long as the connection. Texts for the agent are English like the rest of
//! the protocol. With `--attach` it passes the messages on to the running editor.

use crate::session::Session;
use crate::tools;
use openecraft_api::params::Param;
use openecraft_api::Effect;
use openecraft_assistant::host::{Host, Offer, ToolInfo, INSTRUCTIONS};
use openecraft_assistant::mcp;
use same_file::Handle;
use serde_json::{Map, Value};
use std::io::{BufRead, Write};
use std::path::{Component, Path, PathBuf};

#[cfg(test)]
pub use mcp::PROTOCOL_VERSION;
#[cfg(test)]
pub use openecraft_assistant::host::{CORE, META};

/// Names of the tools to offer, from `OPENECRAFT_MCP_TOOLS` (comma separated; `parts_*`
/// for all tools starting with `parts_`, `core` for [`CORE`], `*` for all), and whether
/// they restrict the agent: naming tools is a boundary the meta tools cannot cross.
/// Without it the core tools are listed (the list of all of them is too long for the
/// context of an agent) and the meta tools reach the rest.
pub fn tools_from_env() -> (Vec<String>, bool) {
    // Unset or empty (the bundle default): core listed, the rest through the meta
    // tools. Set to anything else it restricts, even when it names no tool at all
    // (only commas, or not UTF-8): a boundary the user asked for fails closed.
    let Some(value) = std::env::var_os("OPENECRAFT_MCP_TOOLS") else {
        return (vec!["core".into()], false);
    };
    let Some(value) = value.to_str() else {
        return (Vec::new(), true);
    };
    if value.trim().is_empty() {
        return (vec!["core".into()], false);
    }
    let names: Vec<String> = value.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    (names, true)
}

/// Longest message of one line, as on the HTTP endpoint of the editor.
const MAX_LINE: usize = 16 << 20;

/// The next line of `input`, bounded: `Ok(None)` at the end, `Err` for a line that
/// is too long or not UTF-8, which is skipped so the server keeps serving.
fn next_line(input: &mut impl BufRead) -> Result<Option<Result<String, String>>, String> {
    let mut bytes = Vec::new();
    let mut too_long = false;
    loop {
        let chunk = input.fill_buf().map_err(|e| e.to_string())?;
        if chunk.is_empty() {
            if bytes.is_empty() && !too_long {
                return Ok(None);
            }
            break;
        }
        let end = chunk.iter().position(|b| *b == b'\n').map_or(chunk.len(), |i| i + 1);
        // The bound is the message; its newline is not part of it.
        if bytes.len() + end > MAX_LINE + 1 {
            too_long = true;
        } else if !too_long {
            bytes.extend_from_slice(&chunk[..end]);
        }
        let done = chunk[end - 1] == b'\n';
        input.consume(end);
        if done {
            break;
        }
    }
    if too_long || bytes.strip_suffix(b"\n").unwrap_or(&bytes).len() > MAX_LINE {
        return Ok(Some(Err(format!("message too long: one line may have at most {MAX_LINE} bytes"))));
    }
    Ok(Some(String::from_utf8(bytes).map_err(|_| "message is not UTF-8".to_string())))
}

/// Folder the files of the MCP tools must be in, from `OPENECRAFT_MCP_ROOT` (`*`:
/// anywhere); default the working folder. An agent misled by text it reads cannot
/// read or overwrite files elsewhere (other projects, settings, plugin folders).
pub fn root_from_env() -> Option<PathBuf> {
    match std::env::var("OPENECRAFT_MCP_ROOT").unwrap_or_default().trim() {
        "*" => None,
        "" => std::env::current_dir().ok(),
        dir => Some(PathBuf::from(dir)),
    }
}

/// Which files the calls of an agent may name.
#[derive(Clone, Debug, Default)]
pub struct Limits {
    /// The folder they lie in ([`root_from_env`]).
    pub root: Option<PathBuf>,
    /// The folders of external plugins: what is written there may start with the rights of the user.
    pub plugins: Vec<PathBuf>,
    /// The file of the plugins the user trusts: an agent gives no answer.
    pub answers: Option<PathBuf>,
}

impl Limits {
    pub fn none(&self) -> bool {
        self.root.is_none() && self.plugins.is_empty() && self.answers.is_none()
    }

    /// Refuses a file or folder no agent may use: one outside the root ([`in_root`]) or one kept from agents. For the
    /// parameters of a call ([`confine_call`]) and for every path a tool takes from the project ([`Session::may_use`]).
    pub(crate) fn allows(&self, path: &Path) -> Result<(), String> {
        in_root(self.root.as_deref(), path)?;
        if self.keeps(path) {
            return Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, format!("{} is not open to AI agents: which plugins start on this computer is decided there", shown(path))));
        }
        Ok(())
    }

    /// Whether `path` is one of the files no agent touches, whatever its root is.
    pub(crate) fn keeps(&self, path: &Path) -> bool {
        // A tool that writes files into a folder could write this one.
        let beside = |answers: &Path| answers.parent().is_some_and(|folder| within(path, folder) && within(folder, path));
        self.answers.as_deref().is_some_and(|answers| within(path, answers) || beside(answers)) || self.plugins.iter().any(|dir| within(path, dir))
    }
}

/// Whether `path` is `kept` or lies in it, also when it is named another way (`\\localhost\C$`, a network drive of this
/// computer, a hard link): the folders are compared, not only their names.
fn within(path: &Path, kept: &Path) -> bool {
    let (path, kept) = (resolve(path), resolve(kept));
    if plain(&path).starts_with(&plain(&kept)) {
        return true;
    }
    // What does not exist yet lies in a folder that does.
    let existing = kept.ancestors().find_map(|a| Some((Handle::from_path(a).ok()?, plain(kept.strip_prefix(a).ok()?))));
    let Some((folder, rest)) = existing else { return false };
    path.ancestors().any(|a| Handle::from_path(a).is_ok_and(|h| h == folder) && path.strip_prefix(a).is_ok_and(|p| plain(p).starts_with(&rest)))
}

/// The names of a path as every file system compares them: without case, and on Windows without the endings it
/// ignores (`file.`, `file::$DATA`).
fn plain(path: &Path) -> Vec<String> {
    let name = |c: Component| {
        let text = c.as_os_str().to_string_lossy().to_lowercase();
        match c {
            Component::Normal(_) if cfg!(windows) => text.split(':').next().unwrap_or_default().trim_end_matches(['.', ' ']).to_string(),
            _ => text,
        }
    };
    path.components().map(name).collect()
}

/// Names of parameters that are files or folders in every tool, unless the tool declares otherwise (`Param::no_file`). A
/// parameter nobody declared goes by these names, so that a plugin that says nothing about its files is confined too.
const PATH_PARAMS: [&str; 14] = ["path", "output", "folder", "database", "target", "template", "macros", "logo", "base", "ours", "theirs", "board", "workspaces", "master_data"];

/// Parameters of one tool that name a file unless they hold its content (JSON, starting with `{`), where the
/// same name is no file in other tools (the check scheme of `check`, the report scheme of `report`).
const TOOL_PATH_PARAMS: [(&str, &str); 2] = [("check", "scheme"), ("run_script", "script")];

/// Parameters that name a file or folder in one tool only, where the name means something else in others
/// (tool, parameter).
const TOOL_PATHS: [(&str, &str); 4] = [("sync_library", "source"), ("plugin_install", "source"), ("plugin_sign", "key"), ("file_schemas", "project")];

/// Parameters of the tools that name several files, separated by `;`.
const PATH_LIST_PARAMS: [&str; 1] = ["files"];

/// A path as people write it: without the `\\?\` prefix of a canonical Windows path.
fn shown(path: &Path) -> String {
    openecraft_core::fsys::display_path(path)
}

/// The values of the file and folder parameters of a call of the tool `tool` with the parameters `params`, each with its
/// parameter name. What the tool declares of a parameter decides, else its name.
fn path_values<'a>(tool: &str, params: &[Param], args: &'a Map<String, Value>) -> Vec<(&'a str, &'a str)> {
    let declared = |name: &str| params.iter().find(|p| p.name == name).and_then(|p| p.file);
    args.iter()
        .filter_map(|(name, value)| Some((name.as_str(), value.as_str()?)))
        .filter(|(name, _)| declared(name) != Some(false))
        .flat_map(|(name, value)| {
            let list = PATH_LIST_PARAMS.contains(&name);
            let own = TOOL_PATH_PARAMS.contains(&(tool, name)) && !value.trim_start().starts_with('{');
            let file = declared(name) == Some(true) || own || PATH_PARAMS.contains(&name) || TOOL_PATHS.contains(&(tool, name));
            let values: Vec<&str> = if list { value.split(';').collect() } else if file { vec![value] } else { Vec::new() };
            values.into_iter().map(move |v| (name, v.trim()))
        })
        // Built-in templates are names, not files.
        .filter(|(name, path)| {
            let file = *name != "template" || declared(name) == Some(true) || path.contains(['/', '\\']) || [".oec", ".oecp", ".oecz"].iter().any(|e| path.to_lowercase().ends_with(e));
            !path.is_empty() && file
        })
        .collect()
}

/// Relative file and folder parameters of a call are relative to `root`, not to the
/// folder the client started the server in (Claude Desktop and others choose it).
fn anchor(root: &Path, tool: &str, params: &[Param], args: &mut Map<String, Value>) {
    let relative: Vec<(String, String)> = path_values(tool, params, args).into_iter().filter(|(_, p)| Path::new(p).is_relative()).map(|(n, p)| (n.to_string(), p.to_string())).collect();
    for (name, path) in relative {
        let Some(Value::String(value)) = args.get_mut(&name) else {
            continue;
        };
        let full = root.join(&path).display().to_string();
        *value = if PATH_LIST_PARAMS.contains(&name.as_str()) {
            value.split(';').map(|v| if v.trim() == path { full.clone() } else { v.trim().to_string() }).collect::<Vec<_>>().join("; ")
        } else {
            full
        };
    }
}

/// The absolute path without `.` and `..`, with symbolic links and junctions resolved, also one whose target does not
/// exist.
pub(crate) fn resolve(path: &Path) -> PathBuf {
    follow(path, &mut 64)
}

/// [`resolve`], through at most `links` links without a target: links can name each other.
fn follow(path: &Path, links: &mut u32) -> PathBuf {
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut out = PathBuf::new();
    for c in full.components() {
        match c {
            Component::ParentDir => {
                // Windows takes `..` out of the text of a path, the others go up from where a link leads.
                if !cfg!(windows) {
                    out = follow(&out, links);
                }
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    let mut missing = Vec::new();
    let mut existing = out.as_path();
    while !existing.exists() {
        let (Some(name), Some(parent)) = (existing.file_name(), existing.parent()) else {
            break;
        };
        if let Some(target) = existing.read_link().ok().filter(|_| *links > 0) {
            *links -= 1;
            let mut next = parent.canonicalize().unwrap_or_else(|_| parent.to_path_buf()).join(target);
            next.extend(missing.iter().rev());
            return follow(&next, links);
        }
        missing.push(name.to_owned());
        existing = parent;
    }
    let mut resolved = existing.canonicalize().unwrap_or_else(|_| existing.to_path_buf());
    resolved.extend(missing.iter().rev());
    resolved
}

/// Whether `path` is on a drive or on the network share of the resolved `root`: resolving any other path would already
/// ask another computer or a device.
fn on_known_volume(root: &Path, path: &Path) -> bool {
    use std::path::Prefix::{Disk, VerbatimDisk, VerbatimUNC, UNC};
    fn prefix(p: &Path) -> Option<std::path::Prefix<'_>> {
        match p.components().next() {
            Some(Component::Prefix(p)) => Some(p.kind()),
            _ => None,
        }
    }
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    match (prefix(&full), prefix(root)) {
        (None | Some(Disk(_) | VerbatimDisk(_)), _) => true,
        (Some(UNC(host, share) | VerbatimUNC(host, share)), Some(UNC(h, s) | VerbatimUNC(h, s))) => host.eq_ignore_ascii_case(h) && share.eq_ignore_ascii_case(s),
        _ => false,
    }
}

/// Refuses a file or folder outside `root`, the folder this MCP server may use; without one every path is allowed.
/// Asked before anything looks at the file: the answer does not tell whether it exists.
fn in_root(root: Option<&Path>, path: &Path) -> Result<(), String> {
    let Some(root) = root.map(resolve) else { return Ok(()) };
    if on_known_volume(&root, path) && resolve(path).starts_with(&root) {
        return Ok(());
    }
    Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, format!("{} is outside {}, the folder this MCP server may use (OPENECRAFT_MCP_ROOT)", shown(path), shown(&root))))
}

/// [`Limits::allows`] for a library folder or a file in it (`library_sync::folder_of`), with the links in what a sync or the
/// company library reads there: `library/<standard>/<kind>/<folder>/<file>` and `history/<client>/<segment>`.
pub(crate) fn library_within(limits: &Limits, path: &Path) -> Result<(), String> {
    limits.allows(path)?;
    if limits.none() {
        return Ok(());
    }
    let dir = if path.is_file() { path.parent().unwrap_or(path) } else { path };
    let mut folders = vec![dir.join(openecraft_core::storage::library::DIR), dir.join(openecraft_core::store::history::DIR)];
    folders.iter().try_for_each(|f| limits.allows(f))?;
    // Not deeper than what is read: a link can lead to a folder around it.
    for _ in 0..4 {
        let mut below = Vec::new();
        for entry in folders.iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_file()) {
                limits.allows(&entry.path())?;
                below.push(entry.path());
            }
        }
        folders = below;
    }
    Ok(())
}

/// Relative file and folder parameters of a call of `tool` in `root` ([`anchor`]), files outside it refused
/// ([`Limits::allows`]), those of the plugins and their trust everywhere: for a call and the steps of `batch` and `run_script`, which name
/// their files as they would alone. The scheme of `check` that names a check scheme of the open project `prj` is a name, not a file, and stays as it is.
pub(crate) fn confine_call(limits: &Limits, prj: Option<&openecraft_core::model::Project>, tool: &str, params: &[Param], args: &mut Map<String, Value>) -> Result<(), String> {
    let named = project_scheme(prj, tool, args);
    if let Some(root) = &limits.root {
        anchor(root, tool, params, args);
    }
    let confined = path_values(tool, params, args).into_iter().try_for_each(|(_, path)| limits.allows(Path::new(path)));
    args.extend(named);
    confined
}

/// [`confine_call`] for a call of `name` and, for `batch`, for its steps, which name their files as they would alone. The
/// parameters of a stored script name none: the commands it calls are looked at while it runs ([`step_guard`]).
pub(crate) fn confine_files(session: &Session, limits: &Limits, name: &str, args: &mut Map<String, Value>) -> Result<(), String> {
    if tools::is_script(session, name) {
        return Ok(());
    }
    confine_call(limits, session.project().ok(), name, &tools::params_of(&session.plugins, name), args)?;
    if name == openecraft_api::output::BATCH.name {
        for step in args.get_mut("steps").and_then(Value::as_array_mut).into_iter().flatten() {
            let command = step.get("command").and_then(Value::as_str).unwrap_or_default().to_string();
            if let Some(step_args) = step.get_mut("args").and_then(Value::as_object_mut) {
                confine_files(session, limits, &command, step_args)?;
            }
        }
    }
    Ok(())
}

/// The `scheme` of a call of `check` that names a check scheme of the open project `prj`, taken out of `args`.
fn project_scheme(prj: Option<&openecraft_core::model::Project>, tool: &str, args: &mut Map<String, Value>) -> Option<(String, Value)> {
    let key = args.get("scheme").and_then(Value::as_str).map(str::trim).filter(|_| tool == "check")?;
    prj?.check_settings.find(key)?;
    args.remove_entry("scheme")
}

/// The offer of the session: restricted when `OPENECRAFT_MCP_TOOLS` named tools.
pub(crate) fn offer_of(session: &Session) -> Offer {
    if session.mcp_tools_restricted {
        Offer::new(session.mcp_tools.clone())
    } else {
        Offer::listing(session.mcp_tools.clone())
    }
}

/// One step of `batch` or `run_script` under a restricted offer: the command it
/// names must be offered, and so must the steps of a nested `batch`, so the
/// composite tools are no way around the boundary.
pub(crate) fn check_step(session: &Session, name: &str, args: &Map<String, Value>) -> Result<(), String> {
    if !session.mcp_tools_restricted {
        return Ok(());
    }
    if !offer_of(session).offers(name) {
        return Err(openecraft_api::coded(
            openecraft_api::ErrorKind::Refused,
            format!("{name} is not among the tools this MCP server offers (OPENECRAFT_MCP_TOOLS)"),
        ));
    }
    if matches!(name, "batch" | "run_script") {
        for step in args.get("steps").and_then(Value::as_array).into_iter().flatten() {
            let command = step.get("command").and_then(Value::as_str).unwrap_or_default();
            let step_args = step.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
            check_step(session, command, &step_args)?;
        }
    }
    Ok(())
}

/// The limits of this server for the commands of a stored script, whose arguments are known only while it runs: the
/// restricted offer and the folder of the files hold for each as for a call of its own.
fn step_guard(session: &Session) -> Option<openecraft_api::StepGuard> {
    let offer = session.mcp_tools_restricted.then(|| offer_of(session));
    let limits = session.mcp_limits();
    Some(std::sync::Arc::new(move |prj, command, args| {
        let name = command.name.as_ref() as &str;
        if offer.as_ref().is_some_and(|o| !o.offers(name)) {
            return Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, format!("{name} is not among the tools this MCP server offers (OPENECRAFT_MCP_TOOLS)")));
        }
        limits.as_ref().map_or(Ok(()), |limits| confine_call(limits, Some(prj), name, &command.params, args))
    }))
}

/// The help of a tool for the client. That of a stored script is text of the project, not of this server.
fn described(entry: &tools::Entry) -> String {
    match entry {
        tools::Entry::Plugin(c) if c.script.is_some() => openecraft_assistant::host::script_help(c),
        e => e.help().into(),
    }
}

/// The tools of the session for the protocol: relative files are in the root folder,
/// files outside it are refused.
struct Cli<'a>(&'a mut Session);

impl Cli<'_> {
    fn run(&mut self, name: &str, args: &Map<String, Value>) -> Result<Value, String> {
        self.0.plugins.step_guard = step_guard(self.0);
        let tool = tools::lookup(self.0, name).ok_or_else(|| openecraft_api::coded(openecraft_api::ErrorKind::NotFound, format!("unknown tool: {name}")))?;
        let mut args = args.clone();
        if let Some(limits) = self.0.mcp_limits() {
            confine_files(self.0, &limits, name, &mut args)?;
        }
        // The steps of the composite tools stay inside a restricted offer.
        if matches!(name, "batch" | "run_script") {
            check_step(self.0, name, &args)?;
        }
        tools::call(self.0, tool, &args)
    }
}

impl Host for Cli<'_> {
    fn tools(&self) -> Vec<ToolInfo> {
        let info = |e: &tools::Entry| ToolInfo { name: e.name().into(), help: described(e), params: e.params().to_vec(), effect: e.effect(), open_world: e.open_world(self.0) };
        tools::entries(self.0).iter().map(info).collect()
    }

    fn effect(&self, name: &str, _: &Map<String, Value>) -> Option<Effect> {
        tools::lookup(self.0, name).map(|e| e.effect())
    }

    fn call(&mut self, name: &str, args: &Map<String, Value>) -> Result<Value, String> {
        let result = keep_on_branch(self.0, name).and_then(|_| self.run(name, args));
        if let Err(e) = &result {
            crate::log_file::failed(name, e);
        }
        result
    }

    fn instructions(&self) -> String {
        let mut instructions = INSTRUCTIONS.to_string();
        if let Some(root) = &self.0.mcp_root {
            instructions += &format!(" Files: relative paths are in {}; paths outside this folder are refused.", shown(&resolve(root)));
        }
        instructions
    }

    fn prompts(&self) -> Value {
        openecraft_api::output::prompts_json(&self.0.plugins)
    }

    fn prompt(&self, name: &str, args: &Map<String, Value>) -> Result<String, String> {
        openecraft_api::output::prompt_text(&self.0.plugins, self.0.project()?, name, args)
    }
}

/// An agent kept on a branch (roadmap 3.12) works on it from its first tool on a project folder and cannot leave,
/// merge or discard it, nor write the files of a project past it.
pub(crate) fn keep_on_branch(session: &mut Session, name: &str) -> Result<(), String> {
    let Some(branch) = session.mcp_branch.clone() else { return Ok(()) };
    if tools::branches::LEAVE.contains(&name) {
        return Err(only_branch(&branch));
    }
    if session.branch.is_none() && session.folder().is_some() {
        tools::branches::switch(session, &branch, true)?;
    }
    Ok(())
}

/// Why an agent kept on `branch` does not get a tool or a file.
pub(crate) fn only_branch(branch: &str) -> String {
    openecraft_api::coded(openecraft_api::ErrorKind::Refused, openecraft_i18n::tr_fmt!("This agent works on the branch {} only (OPENECRAFT_MCP_BRANCH)", branch))
}

/// The branch from `OPENECRAFT_MCP_BRANCH`, if set.
pub fn branch_from_env() -> Option<String> {
    branch_of(std::env::var_os("OPENECRAFT_MCP_BRANCH"))
}

/// The branch a value of `OPENECRAFT_MCP_BRANCH` names; none for an empty one. One that is not UTF-8 stays a name, which
/// is none of a branch: a boundary the user asked for fails closed.
fn branch_of(value: Option<std::ffi::OsString>) -> Option<String> {
    value.map(|b| b.to_string_lossy().trim().to_string()).filter(|b| !b.is_empty())
}

/// What the loop of the server hears: a message, the end of the input, or a request of
/// another program to the project folder this server hosts.
enum Heard {
    /// A line, or why it is no message (too long, not UTF-8).
    Line(Result<String, String>),
    /// The input cannot be read.
    Failed(String),
    End,
    Wake,
}

/// The longest wait of the loop for a message while nothing is due.
const WAIT: std::time::Duration = std::time::Duration::from_secs(1);

/// Answers the messages of `input` on `output` until the input ends. The input is read on a
/// thread of its own, so that between the messages, while the agent thinks, the server hosts
/// the project folder it opened for the other programs on this computer: it answers their
/// requests and folds its journal into the files when it is time (`Session::between_calls`).
/// A request that arrives during a tool call is answered after it. At the end the folder
/// gets what it lacks and another program may take it over.
pub fn serve(session: &mut Session, mut input: impl BufRead + Send + 'static, mut output: impl Write) -> Result<(), String> {
    session.origin = openecraft_core::engine::Origin::Mcp;
    session.hosts = true;
    session.mcp_branch = session.mcp_branch.take().or_else(branch_from_env);
    let (tx, heard) = std::sync::mpsc::channel();
    let waker = tx.clone();
    session.set_wake(std::sync::Arc::new(move || _ = waker.send(Heard::Wake)));
    std::thread::Builder::new()
        .name("mcp-input".into())
        .spawn(move || {
            loop {
                let heard = match next_line(&mut input) {
                    Ok(Some(line)) => Heard::Line(line),
                    Ok(None) => Heard::End,
                    Err(e) => Heard::Failed(e),
                };
                let last = !matches!(heard, Heard::Line(_));
                if tx.send(heard).is_err() || last {
                    return;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    let result = answer_messages(session, &heard, &mut output);
    session.close_folder();
    result
}

fn answer_messages(session: &mut Session, heard: &std::sync::mpsc::Receiver<Heard>, output: &mut impl Write) -> Result<(), String> {
    loop {
        let wait = session.fold_due_in().map_or(WAIT, |due| due.min(WAIT));
        match heard.recv_timeout(wait) {
            Ok(Heard::Line(line)) => {
                let reply = match line {
                    Ok(line) if line.trim().is_empty() => None,
                    Ok(line) => match serde_json::from_str::<Value>(&line) {
                        Ok(msg) => handle(session, &msg),
                        Err(e) => Some(mcp::error(Value::Null, -32700, &format!("parse error: {e}"))),
                    },
                    Err(e) => Some(mcp::error(Value::Null, -32700, &format!("parse error: {e}"))),
                };
                if let Some(reply) = reply {
                    writeln!(output, "{reply}").and_then(|_| output.flush()).map_err(|e| e.to_string())?;
                }
            }
            Ok(Heard::Failed(e)) => return Err(e),
            Ok(Heard::End) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            Ok(Heard::Wake) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
        for note in session.between_calls() {
            eprintln!("{note}");
        }
    }
}

/// Answer to one message; `None` for notifications and responses.
pub fn handle(session: &mut Session, msg: &Value) -> Option<Value> {
    let offer = offer_of(session);
    log::trace!("{}", mcp::method(msg).unwrap_or("response"));
    mcp::handle(&mut Cli(session), &offer, msg)
}

/// The address and token of the editor to attach to: the options, otherwise
/// `OPENECRAFT_EDITOR_URL` and `OPENECRAFT_EDITOR_TOKEN`.
pub fn editor_from(url: Option<&str>, token: Option<&str>) -> Result<(String, String), String> {
    let env = |key: &str| std::env::var(key).ok().filter(|v| !v.trim().is_empty());
    let url = url.map(str::to_string).or_else(|| env("OPENECRAFT_EDITOR_URL"));
    let token = token.map(str::to_string).or_else(|| env("OPENECRAFT_EDITOR_TOKEN"));
    match (url, token) {
        (Some(url), Some(token)) => Ok((url.trim().to_string(), token.trim().to_string())),
        _ => Err(openecraft_i18n::tr("mcp --attach needs the address and the token of the editor (AI assistant settings): --attach <url> --token <token> or OPENECRAFT_EDITOR_URL and OPENECRAFT_EDITOR_TOKEN").to_string()),
    }
}

/// A name for the `Mcp-Name` header: as it is when plain ASCII, Base64-wrapped
/// (`=?base64?…?=`) when it is not, as the endpoint reads it.
fn header_name(name: &str) -> String {
    if name.is_ascii() && !name.starts_with("=?base64?") {
        return name.to_string();
    }
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::from("=?base64?");
    for chunk in name.as_bytes().chunks(3) {
        let n = chunk.iter().fold(0u32, |acc, b| (acc << 8) | u32::from(*b)) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            out.push(if i <= chunk.len() { DIGITS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out.push_str("?=");
    out
}

/// Passes the messages of stdin to the MCP server of the running editor and its
/// answers to stdout: for agents that start their servers as programs. The MCP
/// headers of the message (protocol version, method, tool or prompt name) go with
/// it, as the endpoint checks them.
pub fn attach(
    url: &str,
    token: &str,
    mut input: impl BufRead,
    mut output: impl Write,
    send: impl Fn(openecraft_client::ehttp::Request) -> Result<openecraft_client::ehttp::Response, String>,
) -> Result<(), String> {
    // The version negotiated with `initialize`, for the messages after it.
    let mut negotiated: Option<String> = None;
    while let Some(line) = next_line(&mut input)? {
        let line = match line {
            Ok(line) => line,
            Err(e) => {
                writeln!(output, "{}", mcp::error(Value::Null, -32700, &format!("parse error: {e}")))
                    .and_then(|_| output.flush())
                    .map_err(|e| e.to_string())?;
                continue;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let message = serde_json::from_str::<Value>(&line).ok();
        let id = message.as_ref().and_then(|v| v.get("id")).cloned();
        // Only a stateless request or the negotiated revision names the header:
        // the version an `initialize` asks for is negotiated, not asserted, so a
        // client asking for a revision the editor does not speak still gets the
        // handshake answer instead of a refusal.
        let version = message
            .as_ref()
            .and_then(|v| v.pointer("/params/_meta/io.modelcontextprotocol~1protocolVersion").and_then(Value::as_str).map(str::to_string))
            .or_else(|| negotiated.clone());
        // Not `Request::post`: `insert` would add to its default headers, and the
        // endpoint refuses a repeated one.
        let headers = &[("Content-Type", "application/json"), ("Accept", "application/json, text/event-stream")];
        let mut request = openecraft_client::ehttp::Request::new(openecraft_client::ehttp::Method::POST, url, headers).with_body(line.into_bytes());
        request.headers.insert("Authorization", format!("Bearer {token}"));
        if let Some(version) = &version {
            request.headers.insert("MCP-Protocol-Version", version.clone());
        }
        if let Some(method) = message.as_ref().and_then(mcp::method) {
            request.headers.insert("Mcp-Method", method.to_string());
            if matches!(method, "tools/call" | "prompts/get" | "resources/read") {
                let key = if method == "resources/read" { "/params/uri" } else { "/params/name" };
                if let Some(name) = message.as_ref().and_then(|v| v.pointer(key)).and_then(Value::as_str) {
                    request.headers.insert("Mcp-Name", header_name(name));
                }
            }
        }
        request.timeout = None;
        let reply = match send(request) {
            Ok(r) if r.status == 200 => {
                let text = String::from_utf8_lossy(&r.bytes).trim().to_string();
                if let Some(version) = serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|v| v.pointer("/result/protocolVersion").and_then(Value::as_str).map(str::to_string))
                {
                    negotiated = Some(version);
                }
                Some(text)
            }
            Ok(r) if r.status == 202 => None,
            Ok(r) => id.map(|id| {
                match serde_json::from_slice::<Value>(&r.bytes) {
                    Ok(mut body) if body.is_object() => {
                        // A request refused before its message was read: the agent
                        // finds its request by the id.
                        if body["id"].is_null() {
                            body["id"] = id;
                        }
                        body.to_string()
                    }
                    _ => mcp::error(id, -32000, &format!("the editor answered {} {}", r.status, r.status_text)).to_string(),
                }
            }),
            Err(e) => id.map(|id| mcp::error(id, -32000, &format!("the editor cannot be reached: {e}")).to_string()),
        };
        if let Some(reply) = reply.filter(|r| !r.is_empty()) {
            writeln!(output, "{reply}").and_then(|_| output.flush()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
