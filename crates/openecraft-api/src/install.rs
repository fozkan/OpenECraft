//! Installs external plugins into one folder of this computer: from a folder, a ZIP archive or a Git repository
//! (roadmap 2.51). Each plugin is the subfolder of its id ([`crate::Plugins::load_dir`] loads them), with a record
//! beside it of where it came from, for updates.
//!
//! Nothing here starts a program of the plugin: its files are copied and its `plugin.json` is read. git runs without
//! hooks and submodules, and only the transports of [`TRANSPORTS`].

use crate::{coded, external, is_snake_case, ErrorKind};
use openecraft_core::{child, zip};
use openecraft_i18n::{tr, tr_fmt};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// End of the name of a record, after the id of the plugin.
const RECORD: &str = ".install.json";

/// The transports git may use: encrypted ones and repositories on this computer, no helper that runs a command (`ext::`).
const TRANSPORTS: &str = "https:ssh:file";

/// Names Windows takes for devices, also as a folder.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// The time [`Installer::put`] gives a source, from the first question to the last file: nobody watches it.
const PATIENCE: Duration = Duration::from_secs(60);

/// Loads the archive at an address.
pub type Download<'a> = &'a (dyn Fn(&str) -> Result<Vec<u8>, String> + Sync);

/// An installed plugin and where it came from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Installed {
    pub id: String,
    /// The version its `plugin.json` names.
    #[serde(default)]
    pub version: String,
    /// The folder, archive or repository.
    pub source: String,
    /// The folder of the plugin in the source; empty for the source itself.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
    /// The tag of the repository; without one its default branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}

/// The folder the plugins are installed in.
#[derive(Clone)]
pub struct Installer<'a> {
    dir: PathBuf,
    /// Ids an installed plugin cannot have (the built-in plugins).
    reserved: Vec<String>,
    download: Download<'a>,
    /// [`PATIENCE`], shorter in tests.
    patience: Duration,
}

#[derive(Debug, PartialEq)]
enum Source {
    Folder(PathBuf),
    /// A ZIP archive: a file or an address.
    Archive(String),
    Git(String),
}

/// What an update would install.
struct Newer {
    /// The tag of a repository; `None`: its default branch, or the other sources.
    tag: Option<String>,
    /// The version shown.
    name: String,
}

/// A folder of an installation under way, beside the plugins so that they are moved, not copied, into place; deleted
/// when dropped. Its plugins lie deeper than those [`crate::Plugins::load_dir`] finds.
struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn failed(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    |e| tr_fmt!("Cannot write {}: {}", path.display(), openecraft_i18n::io_error(&e))
}

fn unread(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    |e| tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e))
}

/// Moves a file or folder; one another program holds for a moment (on Windows a virus scanner reading new files) is tried
/// again for about three seconds.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut wait = Duration::from_millis(25);
    loop {
        match std::fs::rename(from, to) {
            Err(e) if cfg!(windows) && matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ResourceBusy) && wait < Duration::from_secs(2) => std::thread::sleep(wait),
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) && wait < Duration::from_secs(2) => std::thread::sleep(wait),
            done => return done,
        }
        wait *= 2;
    }
}

fn refused(message: String) -> String {
    coded(ErrorKind::Refused, message)
}

impl<'a> Installer<'a> {
    pub fn new(dir: PathBuf, reserved: Vec<String>, download: Download<'a>) -> Installer<'a> {
        Installer { dir, reserved, download, patience: PATIENCE }
    }

    /// Gives a source in [`Installer::put`] only the time `patience`.
    pub fn within(self, patience: Duration) -> Installer<'a> {
        Installer { patience, ..self }
    }

    /// The folder of the plugin `id`.
    pub fn plugin_dir(&self, id: &str) -> PathBuf {
        self.dir.join(id)
    }

    /// The installed plugins, by id.
    pub fn installed(&self) -> Result<Vec<Installed>, String> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(unread(&self.dir)(e)),
        };
        let names = entries.flatten().filter_map(|e| e.file_name().into_string().ok());
        let mut ids: Vec<String> = names.filter_map(|n| n.strip_suffix(RECORD).map(str::to_string)).collect();
        ids.sort();
        ids.iter().map(|id| self.record(id)).collect()
    }

    /// The record of the plugin `id`; the id is checked before it becomes a path.
    fn record(&self, id: &str) -> Result<Installed, String> {
        let missing = || coded(ErrorKind::NotFound, tr_fmt!("No plugin {} is installed", id));
        if !is_folder_name(id) {
            return Err(missing());
        }
        let path = self.record_path(id);
        let text = std::fs::read_to_string(&path).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { missing() } else { unread(&path)(e) })?;
        let record: Installed = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if record.id != id {
            return Err(tr_fmt!("{} is the record of another plugin: {}", path.display(), record.id));
        }
        Ok(record)
    }

    fn record_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}{RECORD}"))
    }

    /// Installs the plugin of `source` (`<repository>[/folder]`, a folder or a ZIP archive), from its `folder`; of a
    /// repository the tag `version`, otherwise the highest version tag, otherwise the default branch.
    pub fn install(&self, source: &str, folder: &str, version: Option<&str>) -> Result<Installed, String> {
        let (source, folder) = source_of(source, folder)?;
        let staging = self.staging()?;
        let tag = match (&source, version) {
            (Source::Git(url), _) => {
                let remote = Remote::ask(url, None)?;
                match version {
                    Some(name) => Some(remote.tag(url, name)?),
                    None => remote.newest(),
                }
            }
            (_, Some(_)) => return Err(tr("Only a Git repository has versions to choose from").to_string()),
            _ => None,
        };
        let record = self.stage(&source, &folder, tag, &staging.0, None)?;
        if self.record_path(&record.id).exists() || self.plugin_dir(&record.id).symlink_metadata().is_ok() {
            return Err(coded(ErrorKind::NameConflict, tr_fmt!("The plugin {} is installed already: update or uninstall it", record.id)));
        }
        self.place(&staging, &record)?;
        Ok(record)
    }

    /// The newer version the source of the plugin `id` offers, if any.
    pub fn newer(&self, id: &str) -> Result<Option<String>, String> {
        Ok(self.look(&self.record(id)?)?.map(|n| n.name))
    }

    /// Updates the plugin `id` to the newest version of its source, or to the tag `version`; `None` when it is up to
    /// date. The version installed stays when the new one is refused.
    pub fn update(&self, id: &str, version: Option<&str>) -> Result<Option<Installed>, String> {
        let old = self.record(id)?;
        let (source, folder) = source_of(&old.source, &old.folder)?;
        let tag = match (&source, version) {
            (Source::Git(url), Some(name)) => Some(Remote::ask(url, None)?.tag(url, name)?),
            (_, Some(_)) => return Err(tr("Only a Git repository has versions to choose from").to_string()),
            (_, None) => match self.look(&old)? {
                Some(newer) => newer.tag,
                None => return Ok(None),
            },
        };
        let staging = self.staging()?;
        let record = self.stage(&source, &folder, tag, &staging.0, None)?;
        if record.id != id {
            return Err(refused(tr_fmt!("The new version of the plugin {} is another plugin: {}", id, record.id)));
        }
        self.place(&staging, &record)?;
        Ok(Some(record))
    }

    /// Removes the plugin `id` that was installed here.
    pub fn uninstall(&self, id: &str) -> Result<Installed, String> {
        let record = self.record(id)?;
        let (staging, dir, path) = (self.staging()?, self.plugin_dir(id), self.record_path(id));
        // Moved away first: a plugin whose program runs stays whole when Windows refuses to move it.
        if dir.symlink_metadata().is_ok() {
            rename(&dir, &staging.0.join("old")).map_err(failed(&dir))?;
        }
        std::fs::remove_file(&path).map_err(failed(&path))?;
        Ok(record)
    }

    fn look(&self, old: &Installed) -> Result<Option<Newer>, String> {
        let (source, folder) = source_of(&old.source, &old.folder)?;
        if let Source::Git(url) = &source {
            return Ok(Remote::ask(url, None)?.newer(old));
        }
        let new = self.stage(&source, &folder, None, &self.staging()?.0, None)?;
        Ok((new.version != old.version).then_some(Newer { tag: None, name: new.version }))
    }

    fn staging(&self) -> Result<Staging, String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::fs::create_dir_all(&self.dir).map_err(failed(&self.dir))?;
        let dir = self.dir.join(format!(".staging-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        // One a program that was stopped left behind.
        let _ = std::fs::remove_dir_all(&dir);
        self.clear_old_staging();
        std::fs::create_dir(&dir).map_err(failed(&dir))?;
        Ok(Staging(dir))
    }

    /// Removes what was left of attempts of other days: a copy that was given up can hold its files when its folder goes.
    fn clear_old_staging(&self) {
        const DAY: Duration = Duration::from_secs(24 * 60 * 60);
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let old = entry.metadata().is_ok_and(|m| m.is_dir() && m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|age| age > DAY)));
            if old && entry.file_name().to_string_lossy().starts_with(".staging-") {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    /// Copies the plugin in `folder` of `source` to `new` of `staging` and reads it there: its id and API range.
    fn stage(&self, source: &Source, folder: &Path, tag: Option<String>, staging: &Path, until: Option<Instant>) -> Result<Installed, String> {
        let loaded = staging.join("source");
        let mut commit = None;
        let (root, name) = match source {
            Source::Folder(dir) => (dir.clone(), dir.display().to_string()),
            Source::Archive(place) => (unpack(&self.archive(place)?, &loaded)?, place.clone()),
            Source::Git(url) => {
                commit = Some(clone(url, tag.as_deref(), &loaded, until)?);
                (loaded, url.clone())
            }
        };
        let from = inside(&root, folder)?;
        if !from.join(external::MANIFEST).is_file() {
            return Err(coded(ErrorKind::NotFound, tr_fmt!("{} has no {} in the folder {}", name, external::MANIFEST, if folder.as_os_str().is_empty() { ".".to_string() } else { slashes(folder) })));
        }
        if matches!(source, Source::Folder(_)) && self.dir.canonicalize().is_ok_and(|d| d.starts_with(&from)) {
            return Err(refused(tr_fmt!("{} holds the folder of the installed plugins", openecraft_core::fsys::display_path(&from))));
        }
        let new = staging.join("new");
        copy(&from, &new)?;
        let info = external::manifest(&new)?.info;
        if !is_folder_name(&info.id) {
            return Err(refused(tr_fmt!("Plugin id '{}' is not snake_case", info.id)));
        }
        if self.reserved.contains(&info.id) {
            return Err(coded(ErrorKind::NameConflict, tr_fmt!("{} is the id of a built-in plugin", info.id)));
        }
        Ok(Installed { id: info.id, version: info.version, source: name, folder: slashes(folder), tag, commit })
    }

    /// Moves the plugin staged to its folder, with its record; what was there comes back when that fails.
    fn place(&self, staging: &Staging, record: &Installed) -> Result<(), String> {
        let (dir, old, path) = (self.plugin_dir(&record.id), staging.0.join("old"), self.record_path(&record.id));
        let written = staging.0.join("record.json");
        std::fs::write(&written, serde_json::to_string_pretty(record).unwrap_or_default()).map_err(failed(&written))?;
        let replaces = dir.symlink_metadata().is_ok();
        if replaces {
            rename(&dir, &old).map_err(failed(&dir))?;
        }
        let placed = rename(&staging.0.join("new"), &dir).map_err(failed(&dir)).and_then(|()| {
            rename(&written, &path).map_err(|e| {
                let _ = rename(&dir, &staging.0.join("new"));
                failed(&path)(e)
            })
        });
        if placed.is_err() && replaces {
            let _ = rename(&old, &dir);
        }
        placed
    }

    fn archive(&self, place: &str) -> Result<Vec<u8>, String> {
        if place.contains("://") {
            return (self.download)(place);
        }
        std::fs::read(place).map_err(unread(Path::new(place)))
    }
}

impl Installer<'static> {
    /// Installs the plugin `id` of `source`, also in place of the one installed before, once `fits` took the folder it was
    /// fetched to: nothing is replaced by a plugin that is not the one wanted. Of a repository the tag `version` or
    /// `v<version>`, without one as [`Installer::install`]; other sources hold one version, which `fits` looks at. A source
    /// that takes longer than [`PATIENCE`] is given up.
    pub fn put(&self, id: &str, source: &str, folder: &str, version: Option<&str>, fits: &dyn Fn(&Path) -> Result<(), String>) -> Result<Installed, String> {
        if !is_folder_name(id) {
            return Err(refused(tr_fmt!("Plugin id '{}' is not snake_case", id)));
        }
        let dir = self.plugin_dir(id);
        if dir.symlink_metadata().is_ok() && !self.record_path(id).exists() {
            return Err(coded(ErrorKind::NameConflict, tr_fmt!("The folder {} was not made by an installation and is not replaced", dir.display())));
        }
        let staging = self.staging()?;
        let record = self.fetch_in_time(source, folder, version, &staging)?;
        if record.id != id {
            return Err(refused(tr_fmt!("The source holds another plugin: {}", record.id)));
        }
        fits(&staging.0.join("new"))?;
        self.place(&staging, &record)?;
        Ok(record)
    }

    /// [`Self::fetch`] beside this thread: a server or a network folder that does not answer holds up only the thread, which
    /// has nothing but the folder `staging` to write to.
    fn fetch_in_time(&self, source: &str, folder: &str, version: Option<&str>, staging: &Staging) -> Result<Installed, String> {
        let (send, fetched) = mpsc::channel();
        let (until, lang) = (Instant::now() + self.patience, openecraft_i18n::lang());
        let (me, from, folder, version, to) = (self.clone(), source.to_string(), folder.to_string(), version.map(str::to_string), staging.0.clone());
        std::thread::spawn(move || {
            let _ = send.send(openecraft_i18n::with_lang(lang, || me.fetch(&from, &folder, version.as_deref(), &to, until)));
        });
        // A little longer, for git to be stopped.
        match fetched.recv_timeout(self.patience + Duration::from_secs(2)) {
            Ok(Err(e)) if Instant::now() < until => Err(e),
            Ok(Ok(record)) => Ok(record),
            _ => Err(coded(ErrorKind::Cancelled, tr_fmt!("{} did not answer in time: the attempt was stopped after {} s", source, self.patience.as_secs()))),
        }
    }

    fn fetch(&self, source: &str, folder: &str, version: Option<&str>, staging: &Path, until: Instant) -> Result<Installed, String> {
        let (source, folder) = source_of(source, folder)?;
        let tag = match &source {
            Source::Git(url) => {
                let remote = Remote::ask(url, Some(until))?;
                match version {
                    Some(name) => Some(remote.tag(url, name).or_else(|e| remote.tag(url, &format!("v{name}")).map_err(|_| e))?),
                    None => remote.newest(),
                }
            }
            _ => None,
        };
        self.stage(&source, &folder, tag, staging, Some(until))
    }
}

/// An id that is safe as the name of a folder on every system.
fn is_folder_name(id: &str) -> bool {
    let numbered = |s: &str| id.strip_prefix(s).is_some_and(|n| n.len() == 1 && n != "0" && n.as_bytes()[0].is_ascii_digit());
    is_snake_case(id) && id.len() <= 100 && !DEVICES.contains(&id) && !numbered("com") && !numbered("lpt")
}

/// `text` as a path below a folder: no root, drive, `..` or name Windows reads as another one.
fn relative(text: &str) -> Result<PathBuf, String> {
    let mut path = PathBuf::new();
    for name in text.trim_end_matches(['/', '\\']).split(['/', '\\']).filter(|_| !text.is_empty()) {
        if name.is_empty() || name.ends_with(['.', ' ']) || name.contains([':', '\0']) || name.eq_ignore_ascii_case(".git") {
            return Err(refused(tr_fmt!("{} is no folder or file inside the plugin's source", text)));
        }
        path.push(name);
    }
    Ok(path)
}

fn slashes(path: &Path) -> String {
    path.iter().map(|n| n.to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// The folder `folder` of `root`, also after its symbolic links are followed.
fn inside(root: &Path, folder: &Path) -> Result<PathBuf, String> {
    let root = root.canonicalize().map_err(unread(root))?;
    let dir = root.join(folder);
    let dir = dir.canonicalize().map_err(unread(&dir))?;
    if !dir.starts_with(&root) {
        return Err(refused(tr_fmt!("{} is no folder or file inside the plugin's source", slashes(folder))));
    }
    Ok(dir)
}

/// Copies the files of `from` to the new folder `to`, without `.git`. A symbolic link could lead out of the folder: refused.
fn copy(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir(to).map_err(failed(to))?;
    for entry in std::fs::read_dir(from).map_err(unread(from))? {
        let entry = entry.map_err(unread(from))?;
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type().map_err(unread(&path))?;
        if entry.file_name().eq_ignore_ascii_case(".git") {
            continue;
        }
        if kind.is_dir() {
            copy(&path, &target)?;
        } else if kind.is_file() {
            std::fs::copy(&path, &target).map_err(unread(&path))?;
        } else {
            return Err(refused(tr_fmt!("The plugin holds a symbolic link, which is not installed: {}", entry.file_name().to_string_lossy())));
        }
    }
    Ok(())
}

/// Unpacks a ZIP archive to the new folder `to`; the folder of its content: that of its only folder when all lies in one,
/// as in the archives of code hosts.
fn unpack(bytes: &[u8], to: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir(to).map_err(failed(to))?;
    for (name, data) in zip::read_zip(bytes)? {
        let path = to.join(relative(&name)?);
        let folder = name.ends_with(['/', '\\']);
        let dir = if folder { Some(path.as_path()) } else { path.parent() };
        if let Some(dir) = dir {
            std::fs::create_dir_all(dir).map_err(failed(dir))?;
        }
        if !folder {
            std::fs::write(&path, data).map_err(failed(&path))?;
        }
    }
    let top: Vec<PathBuf> = std::fs::read_dir(to).map_err(unread(to))?.flatten().map(|e| e.path()).collect();
    Ok(match top.as_slice() {
        [only] if only.is_dir() => only.clone(),
        _ => to.to_path_buf(),
    })
}

/// What `text` names, with the folder of the plugin in it: `folder`, below the one `text` ends with.
fn source_of(text: &str, folder: &str) -> Result<(Source, PathBuf), String> {
    let text = text.trim();
    // git would read it as an option.
    if text.is_empty() || text.starts_with('-') || text.contains(char::is_control) {
        return Err(refused(tr_fmt!("{} is no folder, archive or Git repository", text)));
    }
    let below = |rest: &str| Ok::<_, String>(relative(rest)?.join(relative(folder)?));
    let archive = |t: &str| t.to_ascii_lowercase().ends_with(".zip");
    let path = Path::new(text);
    if !path.exists() && is_remote(text) {
        let scheme = text.split_once("://").map(|(scheme, _)| scheme.to_ascii_lowercase()).unwrap_or_default();
        if text.split_once("://").is_some_and(|(_, rest)| scheme.starts_with("http") && rest.split('/').next().is_some_and(|host| host.contains('@'))) {
            return Err(refused(tr("The address holds a user name or password, which would be stored: let git's credential helper keep it").to_string()));
        }
        if archive(text) {
            // Its programs run on this computer: nothing on the way may change them.
            if scheme != "https" {
                return Err(refused(tr("An archive is loaded from an address over https only").to_string()));
            }
            return Ok((Source::Archive(text.to_string()), below("")?));
        }
        let (url, rest) = repository_of(text);
        return Ok((Source::Git(url), below(&rest)?));
    }
    let path = std::path::absolute(path).map_err(unread(path))?;
    if path.is_file() && archive(text) {
        return Ok((Source::Archive(path.display().to_string()), below("")?));
    }
    if is_repository(&path) {
        return Ok((Source::Git(path.display().to_string()), below("")?));
    }
    if path.is_dir() {
        return Ok((Source::Folder(path), below("")?));
    }
    // `<repository>/folder` of a bare repository on this computer, which has no such folder on disk.
    if let Some(repo) = path.ancestors().skip(1).find(|p| is_bare(p)) {
        let rest = path.strip_prefix(repo).map(slashes).unwrap_or_default();
        return Ok((Source::Git(repo.display().to_string()), below(&rest)?));
    }
    Err(coded(ErrorKind::NotFound, tr_fmt!("{} is no folder, archive or Git repository", text)))
}

/// `https://…`, `ssh://…`, `file://…`, or `user@host:path` as git writes it; a Windows drive is none.
fn is_remote(text: &str) -> bool {
    text.contains("://") || text.split_once(':').is_some_and(|(host, _)| host.len() > 1 && !host.contains(['/', '\\']))
}

/// The address of the repository and the folder after it: after `.git/`, or after owner and name on GitHub.
fn repository_of(text: &str) -> (String, String) {
    if let Some((repo, rest)) = text.split_once(".git/") {
        return (format!("{repo}.git"), rest.to_string());
    }
    if let Some(path) = text.strip_prefix("https://github.com/") {
        let mut names = path.splitn(3, '/');
        if let (Some(owner), Some(name), Some(rest)) = (names.next(), names.next(), names.next()) {
            return (format!("https://github.com/{owner}/{name}"), rest.to_string());
        }
    }
    (text.to_string(), String::new())
}

fn is_repository(path: &Path) -> bool {
    path.join(".git").exists() || is_bare(path)
}

fn is_bare(path: &Path) -> bool {
    path.join("HEAD").is_file() && path.join("objects").is_dir()
}

/// The tags and the default branch of a repository, with their commits.
#[derive(Default)]
struct Remote {
    head: Option<String>,
    tags: BTreeMap<String, String>,
}

impl Remote {
    fn ask(url: &str, until: Option<Instant>) -> Result<Remote, String> {
        Ok(Remote::read(&git(until, None, &["ls-remote", "--", url, "HEAD", "refs/tags/*"])?))
    }

    fn read(refs: &str) -> Remote {
        let mut remote = Remote::default();
        for (commit, name) in refs.lines().filter_map(|l| l.split_once('\t')) {
            if name == "HEAD" {
                remote.head = Some(commit.to_string());
            } else if let Some(tag) = name.strip_prefix("refs/tags/") {
                // `<tag>^{}`, listed after an annotated tag, is the commit it stands for.
                remote.tags.insert(tag.strip_suffix("^{}").unwrap_or(tag).to_string(), commit.to_string());
            }
        }
        remote
    }

    /// The tag `name`, if the repository has it.
    fn tag(&self, url: &str, name: &str) -> Result<String, String> {
        let known = self.tags.contains_key(name).then(|| name.to_string());
        known.ok_or_else(|| coded(ErrorKind::NotFound, tr_fmt!("{} has no tag {}", url, name)))
    }

    /// The tag of the highest version (`1.2.3`, `v1.2.3`), previews such as `v2.0-beta` left out.
    fn newest(&self) -> Option<String> {
        let releases = self.tags.keys().filter_map(|t| Some((version_of(t).filter(|v| v.release)?, t)));
        releases.max().map(|(_, t)| t.clone())
    }

    fn newer(&self, old: &Installed) -> Option<Newer> {
        let commit = old.commit.as_ref();
        if let Some(tag) = self.newest() {
            let had = old.tag.as_deref().and_then(version_of);
            let higher = had.is_none_or(|had| version_of(&tag).is_some_and(|v| v > had));
            return (higher && self.tags.get(&tag) != commit).then(|| Newer { name: tag.clone(), tag: Some(tag) });
        }
        // A tag chosen by its name stays: nothing says which one follows it.
        let head = self.head.as_ref().filter(|h| old.tag.is_none() && Some(*h) != commit)?;
        Some(Newer { tag: None, name: head.chars().take(10).collect() })
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Version {
    numbers: Vec<u64>,
    /// No preview, which comes before its release.
    release: bool,
}

fn version_of(tag: &str) -> Option<Version> {
    let text = tag.strip_prefix(['v', 'V']).unwrap_or(tag);
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    let (numbers, rest) = text.split_at(end);
    let mut numbers: Vec<u64> = numbers.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    while numbers.last() == Some(&0) {
        numbers.pop();
    }
    Some(Version { numbers, release: rest.is_empty() || rest.starts_with('+') })
}

/// Fetches the tag (or the default branch) of the repository `url` to the new folder `to`; its commit.
fn clone(url: &str, tag: Option<&str>, to: &Path, until: Option<Instant>) -> Result<String, String> {
    let target = to.display().to_string();
    let branch = tag.map(|t| format!("--branch={t}"));
    let mut args = vec!["clone", "--quiet", "--depth=1", "--no-checkout", "--no-recurse-submodules", "--template="];
    args.extend(branch.as_deref());
    args.extend(["--", url, &target]);
    git(until, None, &args)?;
    // The tag by its full name: `--branch` prefers a branch called the same.
    let wanted = tag.map_or("HEAD".to_string(), |t| format!("refs/tags/{t}"));
    git(until, Some(to), &["checkout", "--quiet", "--detach", &wanted])?;
    git(until, Some(to), &["rev-parse", "HEAD"])
}

/// A plugin as it is installed from the repository it is developed in; deleted when dropped.
pub struct Committed(Staging);

impl Committed {
    pub fn dir(&self) -> PathBuf {
        self.0 .0.join("new")
    }
}

/// The plugin in `dir` as installing the last commit would place it: with the line endings of the repository and without
/// the files git ignores. `None` when `dir` belongs to no repository; refused with changes that are not committed, except
/// of the file `except`.
pub fn committed(dir: &Path, except: &str) -> Result<Option<Committed>, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = PathBuf::from(openecraft_core::fsys::display_path(&dir.canonicalize().map_err(unread(dir))?));
    let Some(root) = dir.ancestors().find(|d| d.join(".git").exists()) else { return Ok(None) };
    let but = format!(":(exclude){except}");
    // The line endings of a working copy are no change, whatever the user's own setting for them is.
    let changes = git_with(None, Some(&dir), &["core.autocrlf=input"], &["status", "--porcelain", "--untracked-files=all", "--", ".", &but])?;
    if !changes.is_empty() {
        return Err(refused(tr_fmt!("The plugin in {} has changes that are not committed; it is signed as it is committed", dir.display())));
    }
    // A folder the repository ignores is not part of it.
    if git(None, Some(&dir), &["ls-files", "--", external::MANIFEST])?.is_empty() {
        return Ok(None);
    }
    let staging = std::env::temp_dir().join(format!("openecraft-committed-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir(&staging).map_err(failed(&staging))?;
    let staging = Staging(staging);
    let source = staging.0.join("source");
    clone(&root.display().to_string(), None, &source, None)?;
    copy(&inside(&source, dir.strip_prefix(root).unwrap_or(Path::new("")))?, &staging.0.join("new"))?;
    Ok(Some(Committed(staging)))
}

/// Runs git without what could start a program of the repository or wait for the user, and stops it `until` then, with what
/// it started (ssh, its helper for https); its output.
fn git(until: Option<Instant>, dir: Option<&Path>, args: &[&str]) -> Result<String, String> {
    git_with(until, dir, &[], args)
}

fn git_with(until: Option<Instant>, dir: Option<&Path>, settings: &[&str], args: &[&str]) -> Result<String, String> {
    let mut git = Command::new("git");
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_NAMESPACE"] {
        git.env_remove(name);
    }
    git.env("GIT_ALLOW_PROTOCOL", TRANSPORTS).env("GIT_TERMINAL_PROMPT", "0").env("LC_ALL", "C");
    // Hooks of the user for all repositories could run files of this one; the files stay as committed; a server that
    // stops answering ends the call.
    for setting in ["core.hooksPath=/dev/null", "core.fsmonitor=false", "core.autocrlf=false", "core.longpaths=true", "advice.detachedHead=false", "http.lowSpeedLimit=1", "http.lowSpeedTime=60"].iter().chain(settings) {
        git.args(["-c", setting]);
    }
    if let Some(dir) = dir {
        git.arg("-C").arg(dir);
    }
    // Started by the editor, which has no terminal, or not by the user: ssh fails instead of asking where nobody sees it, and Windows opens no
    // console window.
    if until.is_some() || !std::io::stdin().is_terminal() {
        git.env("SSH_ASKPASS_REQUIRE", "force");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            git.creation_flags(CREATE_NO_WINDOW);
        }
    }
    if until.is_some() {
        // Nobody asked for this call: the credential manager of Windows opens no window to sign in.
        git.env("GCM_INTERACTIVE", "never");
    }
    git.args(args);
    let out = match until {
        Some(until) => child::output(&mut git, until),
        None => git.stdin(Stdio::null()).output(),
    };
    let out = out.map_err(|e| tr_fmt!("Cannot run git: {}", openecraft_i18n::io_error(&e)))?;
    if !out.status.success() {
        return Err(tr_fmt!("git {} failed: {}", args[0], String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(test)]
mod tests;
