//! The set-up of a repository for the projects in it: the merge driver and long paths in its settings, the hooks that
//! check a merge and write the operation journal before a commit, and the GitHub workflow. `setup_git` of the command line
//! and the Git pane share it.

use crate::foreign::{foreign, own_settings, Answers, Question};
use crate::repo::{git, has_work_tree, hooks_folder, repository_git, rev_parse};
use openecraft_core::fsys::{display_path, resolved_path, FileSystem, Native};
use openecraft_i18n::{io_error, tr_fmt};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The command line program git runs, by its full path, with the word it needs before a command.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    path: String,
    word: &'static str,
}

impl Program {
    pub fn named(path: &str) -> Program {
        Program { path: path.to_string(), word: "" }
    }

    /// The command line `exe` of this installation.
    pub fn installed(exe: &Path) -> Program {
        let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
        Program::of_image(exe, env("APPIMAGE").as_deref(), env("APPDIR").as_deref())
    }

    /// An AppImage (`appimage`, mounted at `appdir`) runs from a folder that is gone when it ends: there the image itself.
    fn of_image(exe: &Path, appimage: Option<&Path>, appdir: Option<&Path>) -> Program {
        match (appimage, appdir) {
            (Some(image), Some(mounted)) if image.is_absolute() && mounted.is_absolute() && exe.starts_with(mounted) => Program { path: image.display().to_string(), word: "cli " },
            _ => Program::named(&display_path(exe)),
        }
    }

    /// The call of `command` for the shell git runs drivers and hooks in.
    fn call(&self, command: &str) -> String {
        let path = if cfg!(windows) { self.path.replace('\\', "/") } else { self.path.clone() };
        format!("{} {}{command}", quoted(&path), self.word)
    }

    /// The settings a repository gets: the merge driver and long paths.
    pub(crate) fn settings(&self) -> [(&'static str, String); 3] {
        // git replaces %-placeholders in the whole line, also in the path of the program.
        let driver = self.call("merge_project_file").replace('%', "%%");
        [
            ("merge.openecraft.name", "OpenECraft split project".to_string()),
            ("merge.openecraft.driver", format!("{driver} --base %O --ours %A --theirs %B --name %P")),
            ("core.longpaths", "true".to_string()),
        ]
    }

    /// The hook `name` as the set-up writes it.
    pub(crate) fn hook(&self, name: &str) -> Option<String> {
        [POST_MERGE, PRE_COMMIT].iter().find(|kind| kind.name == name).map(|kind| kind.text(self))
    }
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// A hook of ours: a script around the call of one command.
struct Kind {
    name: &'static str,
    command: &'static str,
    start: &'static str,
    end: &'static str,
}

const POST_MERGE: Kind = Kind {
    name: "post-merge",
    command: "check_merged",
    start: "#!/bin/sh\n# Written by `openecraft-cli setup_git`: lists after a merge what both sides touched in the projects of this repository.\nfound=$(",
    end: ")\n[ -z \"$found\" ] || printf '%s\\n' \"$found\"\n",
};

/// The projects are looked up at each commit: linked worktrees, which can hold others, share the hook.
const PRE_COMMIT: Kind = Kind {
    name: "pre-commit",
    command: "fold_journal",
    start: "#!/bin/sh\n# Written by the Git pane of OpenECraft: writes the operation journals of the projects of this repository into their files\n# before a commit, and refuses it while changes are missing in them.\ngit -c core.quotePath=false ls-files -- ':(icase)*.oecproj' | while IFS= read -r project; do\n  [ ! -f \"$project\" ] || ",
    end: " --path \"./$project\" </dev/null >/dev/null || {\n    # 127: the shell found no such program.\n    [ $? -ne 127 ] || echo \"OpenECraft is not where this hook expects it: run the set-up in its Git pane again, or remove .git/hooks/pre-commit\" >&2\n    exit 1\n  }\ndone\n",
};

impl Kind {
    fn text(&self, program: &Program) -> String {
        format!("{}{}{}", self.start, program.call(self.command), self.end)
    }
}

/// What became of the settings of a repository: all of them, and the values the user had before.
pub struct Settings {
    pub set: Vec<(&'static str, String)>,
    pub replaced: Vec<(&'static str, String)>,
}

/// Registers the merge driver, run as `program`, and long paths in the repository of `dir`.
pub fn register_settings(dir: &Path, program: &Program) -> Result<Settings, String> {
    let (set, mut replaced) = (program.settings().to_vec(), Vec::new());
    for (key, value) in &set {
        match repository_git(dir, &["config", "--local", "--get", key])? {
            (true, old) if old == *value => {}
            (known, old) => {
                let (done, message) = repository_git(dir, &["config", "--local", "--replace-all", key, value])?;
                if !done {
                    return Err(tr_fmt!("git {} failed: {}", format!("config {key}"), message));
                }
                if known {
                    replaced.push((*key, old));
                }
            }
        }
    }
    Ok(Settings { set, replaced })
}

/// What became of a hook.
#[derive(Clone, Debug, PartialEq)]
pub struct Hook {
    pub name: &'static str,
    pub file: String,
    /// The line that does the same in a hook of the user.
    pub call: String,
    pub state: HookState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookState {
    Written,
    /// A hook of the user, which was kept; `calls`: it names the command already.
    Kept { calls: bool },
    /// git takes the hooks from a folder outside the repository (`core.hooksPath`), which other repositories or people
    /// may share: nothing was written.
    Outside,
}

/// Registers the hook `post-merge` in the repository of `dir`, which runs `check_merged` as `program`.
pub fn register_post_merge(dir: &Path, program: &Program) -> Result<Hook, String> {
    register(dir, &POST_MERGE, program, program.call(POST_MERGE.command))
}

/// Registers the hook `pre-commit` in the repository of `dir`, which runs `fold_journal` as `program` for every project
/// folder of a commit. `entry`: the manifest or index in `dir`, for the line of a hook that was kept.
pub fn register_pre_commit(dir: &Path, entry: &str, program: &Program) -> Result<Hook, String> {
    let project = quoted(&format!("./{}{entry}", rev_parse(dir, "--show-prefix")?));
    register(dir, &PRE_COMMIT, program, format!("{} --path {project} >/dev/null || exit 1", program.call(PRE_COMMIT.command)))
}

/// The file of the hook `name` of the repository of `dir`, and whether it lies in the git folder.
fn hook_file(dir: &Path, name: &str) -> Result<(PathBuf, bool), String> {
    let hooks = hooks_folder(dir)?;
    let own = hooks.starts_with(resolved_path(&dir.join(rev_parse(dir, "--git-common-dir")?)));
    Ok((hooks.join(name), own))
}

fn read_hook(file: &Path) -> String {
    Native.read(file).map(|old| String::from_utf8_lossy(&old).into_owned()).unwrap_or_default()
}

fn register(dir: &Path, kind: &Kind, program: &Program, call: String) -> Result<Hook, String> {
    let (file, own) = hook_file(dir, kind.name)?;
    let shown = display_path(&file);
    let hook = |state| Ok(Hook { name: kind.name, file: shown.clone(), call: call.clone(), state });
    if !own {
        return hook(HookState::Outside);
    }
    let failed = |e: std::io::Error| tr_fmt!("Cannot write {}: {}", shown, io_error(&e));
    let text = kind.text(program);
    if let Some(hooks) = file.parent() {
        Native.create_dir_all(hooks).map_err(failed)?;
    }
    match Native.create_new(&file, text.as_bytes()) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            let old = read_hook(&file);
            // Ours only as it was written, but for the program: a line added to it makes it the user's.
            if !old.strip_prefix(kind.start).and_then(|rest| rest.strip_suffix(kind.end)).is_some_and(|call| !call.contains('\n')) {
                return hook(HookState::Kept { calls: old.contains(kind.command) });
            }
            if old != text {
                std::fs::write(&file, &text).map_err(failed)?;
            }
        }
        Err(e) => return Err(failed(e)),
    }
    // git runs no hook that is not executable; Windows has no such mark.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).map_err(failed)?;
    }
    hook(HookState::Written)
}

/// The workflow in a project's repository, below its top folder.
pub const WORKFLOW_FILE: &str = ".github/workflows/openecraft.yml";

/// The workflow template for the project `project` (its manifest or index, from the top folder of the repository),
/// checked with the release of this program.
pub fn workflow(project: &str) -> String {
    // Text for GitHub's expressions, then for a quoted text of YAML.
    let project = project.replace("${{", "${{ '${{' }}").replace('\'', "''");
    include_str!("../templates/project-check.yml").replace("\r\n", "\n").replace("@VERSION@", env!("CARGO_PKG_VERSION")).replace("@PROJECT@", &project)
}

/// What became of the workflow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkflowState {
    Written,
    /// The file was there; `same`: as the template of this version has it.
    Kept { same: bool },
}

/// Where the workflow of the repository of `dir` lies, links resolved.
pub fn workflow_file(dir: &Path) -> Result<PathBuf, String> {
    Ok(resolved_path(&PathBuf::from(rev_parse(dir, "--show-toplevel")?).join(WORKFLOW_FILE)))
}

/// Writes the workflow for the project of the manifest or index `entry` in `dir` (links resolved: the runner tells the
/// case of letters apart) unless its repository has one.
pub fn write_workflow(dir: &Path, entry: &str) -> Result<WorkflowState, String> {
    let file = workflow_file(dir)?;
    let text = workflow(&format!("./{}{entry}", rev_parse(dir, "--show-prefix")?));
    let failed = |e: std::io::Error| tr_fmt!("Cannot write {}: {}", display_path(&file), io_error(&e));
    if let Some(folder) = file.parent() {
        Native.create_dir_all(folder).map_err(failed)?;
    }
    match Native.create_new(&file, text.as_bytes()) {
        Ok(()) => Ok(WorkflowState::Written),
        // git may have changed the line ends.
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(WorkflowState::Kept { same: Native.read(&file).is_ok_and(|old| String::from_utf8_lossy(&old).replace("\r\n", "\n") == text) }),
        Err(e) => Err(failed(e)),
    }
}

/// Whether the merge driver is registered in the repository of `dir` as `program`, with long paths.
pub(crate) fn has_driver(dir: &Path, program: &Program) -> Result<bool, String> {
    let settings = own_settings(dir)?;
    // The last value counts.
    Ok(program.settings().iter().all(|(key, value)| settings.iter().rev().find(|(own, _)| own == key).is_some_and(|(_, own)| own == value)))
}

/// Whether the repository of `dir` has what [`set_up`] registers: the settings for `program`, and hooks that call it,
/// also those of the user.
pub fn is_set_up(dir: &Path, program: &Program) -> Result<bool, String> {
    if !has_driver(dir, program)? {
        return Ok(false);
    }
    for kind in [POST_MERGE, PRE_COMMIT] {
        if !read_hook(&hook_file(dir, kind.name)?.0).contains(kind.command) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// What became of [`set_up`].
pub enum SetUp {
    /// Nothing was changed: the repository names programs the user has not allowed.
    Asks(Question),
    Done(Done),
}

pub struct Done {
    /// The settings that had another value, with it.
    pub replaced: Vec<(&'static str, String)>,
    pub hooks: [Hook; 2],
    /// The workflow, when it was asked for: its file and what became of it.
    pub workflow: Option<(String, WorkflowState)>,
}

/// Sets up the repository of the project of the manifest or index `entry` in `dir`, made where there is none: the
/// settings, the hooks and, with `with_workflow`, the workflow. Done again, it changes nothing.
pub fn set_up(dir: &Path, entry: &str, program: &Program, with_workflow: bool, answers: &Answers) -> Result<SetUp, String> {
    if has_work_tree(dir)? {
        let question = foreign(dir, Some(program))?;
        if !question.allowed(answers) {
            return Ok(SetUp::Asks(question));
        }
    } else {
        // What a template of the user puts into it is the user's.
        git(dir, &["init", "-q"], None)?;
    }
    let replaced = register_settings(dir, program)?.replaced;
    let hooks = [register_post_merge(dir, program)?, register_pre_commit(dir, entry, program)?];
    let workflow = if with_workflow {
        let file = workflow_file(dir)?;
        // A link in the repository can lead anywhere.
        if !file.starts_with(resolved_path(&PathBuf::from(rev_parse(dir, "--show-toplevel")?))) {
            return Err(tr_fmt!("{} is outside the repository", display_path(&file)));
        }
        Some((display_path(&file), write_workflow(&resolved_path(dir), entry)?))
    } else {
        None
    };
    Ok(SetUp::Done(Done { replaced, hooks, workflow }))
}

#[cfg(test)]
mod tests;
