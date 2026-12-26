//! What the repository of a project folder itself, not the user, has git run: hooks, the programs its settings name, and
//! the hooks of a remote that is a folder. A folder from someone else can bring them with its `.git`, so the user is asked
//! before git runs one (the plan of roadmap 3.29, "Security"). Finding them runs none of them.

use crate::repo::{git, git_path, hooks_folder, repository_git, rev_parse};
use crate::setup::Program;
use openecraft_core::fsys::{display_path, resolved_path, FileSystem, Native};
use openecraft_core::storage::sha256;
use openecraft_i18n::{io_error, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The answers of this user on this computer: what was allowed in each repository, by its git folder.
pub type Answers = BTreeMap<String, BTreeSet<String>>;

/// The programs of a repository to ask the user about.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// The git folder of the repository, which its linked worktrees share.
    repository: String,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The setting with its value, or the file of a hook, on one line.
    pub text: String,
    pub(crate) hook: bool,
    /// The hash of all of it: a setting with its value, a hook by its name and content.
    id: String,
}

impl Question {
    /// Whether nothing is left to ask: the user allowed every one as it is now.
    pub fn allowed(&self, answers: &Answers) -> bool {
        let known = answers.get(&self.repository);
        self.items.iter().all(|item| known.is_some_and(|known| known.contains(&item.id)))
    }

    /// Notes a yes to what this question lists, beside those before: the hooks of another branch or linked worktree can differ.
    pub fn allow(&self, answers: &mut Answers) {
        answers.entry(self.repository.clone()).or_default().extend(self.items.iter().map(|item| item.id.clone()));
    }

    /// The question of a pull of `commit` that was not made: what is not in the folder says where to read it.
    pub(crate) fn brought(mut self, answers: &Answers, commit: &str) -> Question {
        let known = answers.get(&self.repository);
        for item in self.items.iter_mut().filter(|item| !known.is_some_and(|known| known.contains(&item.id))) {
            item.text = tr_fmt!("{} (as the pull brings it: read it in the commit {})", item.text, commit.get(..8).unwrap_or(commit));
        }
        self
    }
}

/// The hooks of the repository around `dir` and its own settings that name programs, but for those [`crate::setup`]
/// writes for `program`. An error with git before 2.26, which cannot tell whose a setting is.
pub fn foreign(dir: &Path, program: Option<&Program>) -> Result<Question, String> {
    let common = resolved_path(&dir.join(rev_parse(dir, "--git-common-dir")?));
    let settings = own_settings(dir)?;
    let has_address = |name: &str| settings.iter().any(|(key, _)| *key == format!("remote.{name}.url"));
    let mut items: Vec<Item> = settings
        .iter()
        .filter(|(key, value)| names_program(key, value) && !program.is_some_and(|p| p.settings().iter().any(|(own, set)| own == key && set == value)))
        .map(|(key, value)| Item { text: one_line(&format!("{key} = {value}")), hook: false, id: sha256(format!("setting\0{key}\0{value}").as_bytes()) })
        .collect();
    items.extend(settings.iter().filter(|(key, value)| leads_here(key, value, &has_address)).map(|(key, value)| Item {
        text: tr_fmt!("{} (a repository in a folder: git runs its hooks on this computer)", one_line(&format!("{key} = {value}"))),
        hook: false,
        id: sha256(format!("setting\0{key}\0{value}").as_bytes()),
    }));
    let top = PathBuf::from(rev_parse(dir, "--show-toplevel")?);
    // As git names the folder, which a link in the repository can lead out of it, and where it lies.
    let named = git_path(&top, "hooks")?;
    let hooks = resolved_path(&named);
    let in_repository = named.starts_with(&top) || hooks.starts_with(&common) || hooks.starts_with(resolved_path(&top));
    // A folder the user's own settings name is the user's, unless it lies in the repository.
    let by_user = !settings.iter().any(|(key, _)| key == "core.hookspath") && repository_git(dir, &["config", "--get", "core.hooksPath"])?.0;
    if in_repository || !by_user {
        for (name, file) in hook_files(&hooks)? {
            let content = Native.read(&file).map_err(|e| cannot(&file, &e))?;
            if program.is_some_and(|p| p.hook(&name).is_some_and(|own| own.as_bytes() == content)) {
                continue;
            }
            // Not by its path, which linked worktrees do not share.
            items.push(Item { id: sha256(format!("hook\0{name}\0{}", sha256(&content)).as_bytes()), text: one_line(&display_path(&file)), hook: true });
        }
    }
    items.sort_by(|a, b| a.text.cmp(&b.text));
    items.dedup();
    Ok(Question { repository: display_path(&common), items })
}

/// Whether git can bring other hooks when it changes the files of the work tree `top`: the folder of the hooks is one of
/// them, or it or one in it is a link, which can lead through the work tree also where it leads to nothing yet or out of
/// it again. A folder that is not there yet counts, as git can make it.
pub(crate) fn hooks_can_change(top: &Path) -> Result<bool, String> {
    // Without a slash at the end, which would follow a link.
    let named: PathBuf = git_path(top, "hooks")?.components().collect();
    let common = resolved_path(&top.join(rev_parse(top, "--git-common-dir")?));
    let (hooks, tree) = (resolved_path(&named), resolved_path(top));
    let stays = hooks.exists() && (hooks.starts_with(&common) || !hooks.starts_with(&tree));
    // A link in the work tree that leads out of it can become a folder.
    let in_tree = named.strip_prefix(top).is_ok_and(|rest| !rest.starts_with(".git"));
    if in_tree || !stays || named.is_symlink() {
        return Ok(true);
    }
    Ok(hooks.is_dir() && Native.list(&hooks).map_err(|e| cannot(&hooks, &e))?.iter().any(|entry| entry.stat.is_link))
}

/// Refuses to bring the files `names` into the work tree `top` where the settings of the repository include one of them:
/// with it come settings that name programs, which git would run before the user is asked.
pub(crate) fn keeps_settings(top: &Path, names: &BTreeSet<String>) -> Result<(), String> {
    let out = git(top, &["config", "--includes", "--show-origin", "-z", "--list"], None)?;
    let out = String::from_utf8_lossy(&out);
    let fields: Vec<&str> = out.split('\0').collect();
    let mut files: BTreeSet<PathBuf> = BTreeSet::new();
    for field in fields.as_chunks::<2>().0 {
        let Some(file) = field[0].strip_prefix("file:").map(|file| top.join(file)) else { continue };
        let (key, value) = field[1].split_once('\n').unwrap_or((field[1], ""));
        // One that is not there yet, or is empty, has no setting of its own.
        if key == "include.path" || (key.starts_with("includeif.") && key.ends_with(".path")) {
            files.extend(file.parent().map(|folder| folder.join(value)));
        }
        files.insert(file);
    }
    let tree = resolved_path(top);
    for file in files {
        // The file, and the link that leads to it.
        let link = file.parent().zip(file.file_name()).map(|(folder, name)| resolved_path(folder).join(name));
        for path in [Some(resolved_path(&file)), link].into_iter().flatten() {
            let Ok(path) = path.strip_prefix(&tree) else { continue };
            let path = path.to_string_lossy().replace('\\', "/").to_lowercase();
            if let Some(name) = names.iter().find(|name| name.to_lowercase() == path) {
                return Err(tr_fmt!("The other side has another {}, a file the settings of this repository include: it can name programs for git to run. Read it, and bring it here with git in a terminal", name));
            }
        }
    }
    Ok(())
}

/// Whether the repository of `dir` has a file for the hook `name`.
pub(crate) fn has_hook(dir: &Path, name: &str) -> Result<bool, String> {
    Ok(hook_files(&hooks_folder(dir)?)?.iter().any(|(hook, _)| hook == name))
}

fn cannot(path: &Path, e: &std::io::Error) -> String {
    tr_fmt!("Cannot read {}: {}", display_path(path), io_error(e))
}

/// The files of `folder` that can be hooks: git names them with letters and hyphens, whatever hooks a later version adds.
fn hook_files(folder: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    // Also no folder on purpose: `core.hooksPath=/dev/null` switches the hooks off.
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let listed = Native.list(folder).map_err(|e| cannot(folder, &e))?;
    let named = listed.into_iter().filter_map(|entry| {
        let name = entry.name.to_ascii_lowercase();
        let name = name.strip_suffix(".exe").unwrap_or(&name).to_string();
        (name.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') && entry.path.is_file()).then_some((name, entry.path))
    });
    Ok(named.collect())
}

/// The settings of the repository itself with the files they include, not those of the user: key and value. The keys are
/// as git gives them, in small letters but for the middle part.
pub(crate) fn own_settings(dir: &Path) -> Result<Vec<(String, String)>, String> {
    // All of them: a pattern of git can miss a name that is no text.
    let out = git(dir, &["config", "--includes", "--show-scope", "-z", "--list"], None)?;
    let out = String::from_utf8_lossy(&out);
    let fields: Vec<&str> = out.split('\0').collect();
    let own = fields.as_chunks::<2>().0.iter().filter(|f| !matches!(f[0], "system" | "global" | "command"));
    Ok(own.map(|f| f[1].split_once('\n').unwrap_or((f[1], ""))).map(|(key, value)| (key.to_string(), value.to_string())).collect())
}

/// Whether git, or git LFS, can run a program for the setting. The file system monitor is off for every call.
fn names_program(key: &str, value: &str) -> bool {
    let (section, rest) = key.split_once('.').unwrap_or((key, ""));
    match (section, rest.rsplit('.').next().unwrap_or_default()) {
        ("core", name) => matches!(name, "hookspath" | "sshcommand" | "gitproxy" | "editor" | "pager" | "askpass" | "alternaterefscommand"),
        ("filter", name) => matches!(name, "clean" | "smudge" | "process"),
        ("diff", name) => matches!(name, "external" | "command" | "textconv"),
        ("gpg", name) => matches!(name, "program" | "defaultkeycommand"),
        ("remote", name) => matches!(name, "uploadpack" | "receivepack" | "vcs"),
        ("trailer", name) => matches!(name, "command" | "cmd"),
        ("lfs", name) => matches!(name, "clean" | "smudge" | "path" | "standalonetransferagent"),
        ("mergetool" | "difftool" | "browser" | "man", name) => matches!(name, "cmd" | "path"),
        // `pager.<command>` switches the pager on or off, or names one.
        ("pager", _) => !matches!(value.to_ascii_lowercase().as_str(), "" | "true" | "false" | "yes" | "no" | "on" | "off" | "1" | "0"),
        ("alias", _) => value.trim_start().starts_with('!'),
        ("submodule", "update") => value.starts_with('!'),
        ("credential", "helper") | ("merge", "driver") | ("hook", "command") | ("sequence", "editor") | ("protocol", "allow") => true,
        ("interactive", "difffilter") | ("gc", "recentobjectshook") | ("uploadpack", "packobjectshook") | ("include" | "includeif", "path") => true,
        _ => false,
    }
}

/// Whether the setting can lead a fetch or push to a repository in a folder, whose hooks and settings git uses on this
/// computer. `has_address`: whether a remote has one; git takes the name of one without for a folder.
fn leads_here(key: &str, value: &str, has_address: &dyn Fn(&str) -> bool) -> bool {
    let (section, rest) = key.split_once('.').unwrap_or((key, ""));
    let (name, last) = rest.rsplit_once('.').unwrap_or(("", rest));
    match (section, last) {
        // Programs of a remote are asked about already.
        ("remote", "uploadpack" | "receivepack" | "vcs") => false,
        ("remote", "url" | "pushurl") => is_folder(value),
        ("remote", "pushdefault") | ("branch", "remote" | "pushremote") => value != "." && !has_address(value) && is_folder(value),
        ("remote", _) => !name.is_empty() && !has_address(name) && is_folder(name),
        // Rewrites addresses, those of a server too.
        ("url", "insteadof" | "pushinsteadof") => true,
        _ => false,
    }
}

/// Whether git takes `address` for a folder and not for a server; in doubt a folder.
fn is_folder(address: &str) -> bool {
    if address.contains("://") {
        return !["http://", "https://", "ssh://", "git://", "git+ssh://", "ssh+git://"].iter().any(|scheme| address.starts_with(scheme));
    }
    // `host:path`, but for the letter of a drive.
    let drive = cfg!(windows) && address.chars().nth(1) == Some(':');
    drive || !address.split('/').next().is_some_and(|start| start.contains(':'))
}

/// `text` on one line, so that no value looks like another entry.
fn one_line(text: &str) -> String {
    text.chars().flat_map(|c| if c.is_control() { c.escape_default().collect::<Vec<_>>() } else { vec![c] }).collect()
}

#[cfg(test)]
mod tests;
