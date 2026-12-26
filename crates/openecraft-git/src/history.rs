//! The commit that brought each line of the history of a project (`history/<client>/<segment>`, `openecraft_core::
//! store::journal_history`): the first one that has the line, on whatever branch it was made and wherever the project
//! folder was then. Only reads what is on this computer: nothing is fetched, and git runs no other program for it.

use crate::repo::{commit_of, filtered, git, git_command, git_path, offline};
use crate::run::piped;
use crate::status::old_folder;
use openecraft_core::object_history::line_key;
use openecraft_core::store::journal_history::DIR;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::Arc;

/// A commit that brought a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    /// Shortened.
    pub id: String,
    /// The one before it (of a merge the first): none for a first commit, and where this clone does not have it.
    pub before: Option<String>,
    /// The clone was cut off here (a shallow clone): there are commits before it.
    pub cut: bool,
    /// The day of the commit (`YYYY-MM-DD`).
    pub day: String,
    /// The first line of its message.
    pub title: String,
}

/// Where a line comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Commit(Arc<Commit>),
    /// This commit has it, or one before it that this clone lacks brought it.
    UpTo(Arc<Commit>),
    /// No commit of the branch checked out, or of the merge under way, has it.
    NoCommit,
    /// Files of commits that could have it are not on this computer.
    Unknown,
}

/// A line to look up: its segment (`client/name`) and its [`line_key`].
pub type Wanted = (String, [u8; 32]);

/// A segment as a commit has it.
struct Version {
    commit: usize,
    /// The folder of the project then, as `git rev-parse --show-prefix` gives it.
    place: String,
    segment: String,
    /// The object of its content; none: the commit removed it.
    blob: Option<String>,
    added: bool,
}

/// The commits, the newest first, and what they made of the segments.
type Changes = (Vec<Arc<Commit>>, Vec<Version>);

/// Looks up the commits of the lines `wanted` of the project of the manifest `entry` in `dir`, the newest segments first. `found` takes the places
/// in `wanted` with their origins, one segment after the other; `cancelled` is asked all along, and a yes ends it.
pub fn origins(dir: &Path, entry: &str, wanted: &[Wanted], found: &mut dyn FnMut(Vec<(usize, Origin)>), cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    offline(|| {
        let mut heads = Vec::new();
        for head in ["HEAD", "MERGE_HEAD"] {
            // Before the first commit there is no HEAD, and seldom a merge.
            heads.extend(commit_of(dir, head));
        }
        if heads.is_empty() || wanted.is_empty() {
            found((0..wanted.len()).map(|at| (at, Origin::NoCommit)).collect());
            return Ok(());
        }
        let Some((commits, mut versions)) = versions(dir, &heads, cancelled)? else { return Ok(()) };
        // Also the folder it was in until a move that is not committed yet.
        let prefix = git(dir, &["rev-parse", "--show-prefix"], None)?;
        // Its name can start with a space.
        let prefix = String::from_utf8_lossy(&prefix).trim_end_matches(['\r', '\n']).to_string();
        let now = old_folder(dir, &heads[0], entry)?.into_iter().chain([prefix]);
        let places = places(&versions, &commits, now.collect());
        versions.retain(|v| places.contains(&v.place));
        let mut by_segment: HashMap<&str, Vec<&Version>> = HashMap::new();
        for version in &versions {
            by_segment.entry(&version.segment).or_default().push(version);
        }
        let mut segments: HashMap<&str, HashMap<[u8; 32], Vec<usize>>> = HashMap::new();
        for (at, (segment, key)) in wanted.iter().enumerate() {
            segments.entry(segment).or_default().entry(*key).or_default().push(at);
        }
        let mut segments: Vec<_> = segments.into_iter().collect();
        // By the day the name starts with.
        segments.sort_by_key(|(segment, _)| std::cmp::Reverse(segment.split_once('/').map_or(*segment, |(_, name)| name)));
        let mut blobs = Blobs { dir: dir.to_path_buf(), git: None };
        for (segment, lines) in segments {
            match origins_in(by_segment.get(segment).map_or(&[], Vec::as_slice), lines, &commits, &mut blobs, cancelled) {
                Some(origins) => found(origins),
                None => return Ok(()),
            }
        }
        Ok(())
    })
}

/// The origins of the `lines` of a segment with the `versions` of it, the newest first; none: cancelled.
fn origins_in(versions: &[&Version], mut lines: HashMap<[u8; 32], Vec<usize>>, commits: &[Arc<Commit>], blobs: &mut Blobs, cancelled: &dyn Fn() -> bool) -> Option<Vec<(usize, Origin)>> {
    let (mut found, mut read, mut missing, mut last) = (Vec::new(), HashSet::new(), false, Vec::new());
    for version in versions.iter().rev() {
        if lines.is_empty() {
            break;
        }
        if cancelled() {
            return None;
        }
        let Some(blob) = version.blob.as_ref().filter(|blob| read.insert(blob.as_str())) else { continue };
        // One that a filter (git LFS) keeps in another form tells no line.
        let Some(content) = blobs.read(blob).filter(|content| filtered(&version.segment, content).is_none()) else {
            missing = true;
            continue;
        };
        let commit = &commits[version.commit];
        // A segment grows at its end: what the version before has was looked at.
        let seen = if content.starts_with(&last) { last.len() } else { 0 };
        for line in content[seen..].split_inclusive(|b| *b == b'\n') {
            for at in lines.remove(&line_key(line)).into_iter().flatten() {
                found.push((at, if missing || commit.cut { Origin::UpTo(commit.clone()) } else { Origin::Commit(commit.clone()) }));
            }
        }
        last = content;
        last.truncate(last.iter().rposition(|b| *b == b'\n').map_or(0, |end| end + 1));
    }
    let left = if missing { Origin::Unknown } else { Origin::NoCommit };
    found.extend(lines.into_values().flatten().map(|at| (at, left.clone())));
    Some(found)
}

/// The folders the project was in, from those of `now` back: a commit that has a segment added in one of them and removed in
/// another moved it. One that only adds it made a copy, whose lines that commit brought.
fn places(versions: &[Version], commits: &[Arc<Commit>], now: HashSet<String>) -> HashSet<String> {
    let mut removed: HashMap<(usize, &str), Vec<&str>> = HashMap::with_capacity(commits.len());
    for v in versions.iter().filter(|v| v.blob.is_none()) {
        removed.entry((v.commit, &v.segment)).or_default().push(&v.place);
    }
    let mut places = now;
    loop {
        let from = versions.iter().filter(|v| v.added && places.contains(&v.place)).filter_map(|v| removed.get(&(v.commit, v.segment.as_str()))).flatten();
        let from: Vec<String> = from.filter(|place| !places.contains(**place)).map(|place| place.to_string()).collect();
        if from.is_empty() {
            return places;
        }
        places.extend(from);
    }
}

/// The commits of `heads` and before that changed a segment of any project, the newest first (a commit before those it
/// follows), and the segments they changed; none: cancelled. A merge has those that none of its parents has as it has them.
fn versions(dir: &Path, heads: &[String], cancelled: &dyn Fn() -> bool) -> Result<Option<Changes>, String> {
    // Whatever the settings of the repository say. No signature is checked, and a list of files needs no textconv.
    let mut args = vec!["-c", "log.follow=false", "-c", "log.showRoot=true", "-c", "diff.relative=false", "log", "--topo-order", "--no-show-signature", "--no-ext-diff", "--no-textconv"];
    args.extend(["--encoding=UTF-8", "--no-renames", "-c", "--root", "--raw", "--no-abbrev", "-z", "--format=%x01%H%x01%P%x01%cs%x01%s"]);
    args.extend(heads.iter().map(String::as_str));
    let files = format!(":(top,glob)**/{DIR}/*/*.jsonl");
    args.extend(["--", &files]);
    let Some(out) = piped(git_command(dir, &args), "log", cancelled)? else { return Ok(None) };
    // The commits a shallow clone ends at: git shows them as if nothing was before them.
    let cut = std::fs::read_to_string(git_path(dir, "shallow")?).unwrap_or_default();
    let cut: HashSet<&str> = cut.lines().collect();
    let out = String::from_utf8_lossy(&out);
    let (mut commits, mut versions) = (Vec::new(), Vec::new());
    let mut parts = out.split('\0').map(|part| part.trim_start_matches('\n'));
    while let Some(part) = parts.next() {
        if let Some(fields) = part.strip_prefix('\x01') {
            let fields: Vec<&str> = fields.splitn(4, '\x01').collect();
            let &[id, before, day, title] = &fields[..] else { continue };
            let before = before.split(' ').next().filter(|before| !before.is_empty()).map(short);
            commits.push(Arc::new(Commit { id: short(id), before, cut: cut.contains(id), day: day.to_string(), title: title.to_string() }));
        } else if part.starts_with(':') {
            // One mode and one object per parent, then those of the commit and what became of the file.
            let parents = part.bytes().take_while(|b| *b == b':').count();
            let fields: Vec<&str> = part[parents..].split(' ').collect();
            let (Some(path), Some(blob), Some(commit)) = (parts.next(), fields.get(2 * parents + 1), commits.len().checked_sub(1)) else { continue };
            let Some((place, segment)) = place_of(path) else { continue };
            let none = |oid: &str| oid.bytes().all(|b| b == b'0');
            let added = fields[parents + 1..2 * parents + 1].iter().all(|oid| none(oid));
            versions.push(Version { commit, place: place.to_string(), segment: segment.to_string(), blob: (!none(blob)).then(|| blob.to_string()), added });
        }
    }
    Ok(Some((commits, versions)))
}

/// The commit `id` as it is shown and asked for: git shortens none where it gives the objects of the files whole.
fn short(id: &str) -> String {
    id.get(..10).unwrap_or(id).to_string()
}

/// The folder of the project and the segment (`client/name`) of the file `path` of a history.
fn place_of(path: &str) -> Option<(&str, &str)> {
    let (segment, _) = path.rmatch_indices('/').nth(1)?;
    let folder = path[..segment].strip_suffix(DIR)?;
    (folder.is_empty() || folder.ends_with('/')).then_some((folder, &path[segment + 1..]))
}

/// Reads objects with one git, which is started when it is needed and ends with this.
struct Blobs {
    dir: PathBuf,
    git: Option<(Child, ChildStdin, BufReader<ChildStdout>)>,
}

impl Blobs {
    /// The content of the object; none where it is not on this computer.
    fn read(&mut self, blob: &str) -> Option<Vec<u8>> {
        let content = self.ask(blob);
        // git before 2.45 ends when it lacks an object it must not fetch.
        if content.is_err() {
            self.stop();
        }
        content.ok().flatten()
    }

    fn ask(&mut self, blob: &str) -> std::io::Result<Option<Vec<u8>>> {
        if self.git.is_none() {
            let mut child = git_command(&self.dir, &["cat-file", "--batch"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
            let pipes = child.stdin.take().zip(child.stdout.take()).ok_or(std::io::ErrorKind::BrokenPipe)?;
            self.git = Some((child, pipes.0, BufReader::new(pipes.1)));
        }
        let Some((_, input, output)) = &mut self.git else { return Ok(None) };
        input.write_all(format!("{blob}\n").as_bytes())?;
        input.flush()?;
        let mut header = String::new();
        if output.read_line(&mut header)? == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        let Some(size) = header.trim_end().split_once(" blob ").and_then(|(_, size)| size.parse::<usize>().ok()) else { return Ok(None) };
        // The content ends with a newline of git's own.
        let mut content = vec![0; size + 1];
        output.read_exact(&mut content)?;
        content.pop();
        Ok(Some(content))
    }

    fn stop(&mut self) {
        if let Some((mut child, ..)) = self.git.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Blobs {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests;
