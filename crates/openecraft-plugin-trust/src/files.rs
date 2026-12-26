//! The files of a plugin and their digest.

use crate::signature::SIGNATURE;
use openecraft_api::{coded, ErrorKind};
use openecraft_i18n::tr_fmt;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// First in what the digest is made of; another way to make it gets another name.
const FORMAT: &[u8] = b"openecraft-plugin-files-v1\n";

/// Up to this size of all files the digest is made again before each start; above it their times stand for the content.
pub const SMALL: u64 = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    size: u64,
    changed: Option<SystemTime>,
}

type Stamps = BTreeMap<String, Stamp>;

/// The files of a plugin as they were when their digest was made.
#[derive(Clone, Debug)]
pub struct Files {
    dir: PathBuf,
    stamps: Stamps,
    digest: String,
}

impl Files {
    /// Reads every file of the plugin in the folder `dir`, except its signature and `.git`. What cannot be part of the digest is an
    /// error, never left out: a symbolic link, a file that cannot be read, names that are the same on some systems.
    pub fn read(dir: &Path) -> Result<Files, String> {
        let stamps = stamps(dir)?;
        let digest = digest(dir, stamps.keys())?;
        Ok(Files { dir: dir.to_path_buf(), stamps, digest })
    }

    /// SHA-256 as 64 hexadecimal digits.
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// An error when the files are not those of the digest any more.
    pub fn unchanged(&self) -> Result<(), String> {
        let now = stamps(&self.dir)?;
        let same = if self.stamps.values().map(|s| s.size).sum::<u64>() <= SMALL {
            let sizes = |s: &Stamps| s.iter().map(|(name, s)| (name.clone(), s.size)).collect::<Vec<_>>();
            sizes(&now) == sizes(&self.stamps) && digest(&self.dir, now.keys())? == self.digest
        } else {
            now == self.stamps
        };
        if same {
            return Ok(());
        }
        Err(coded(ErrorKind::Refused, tr_fmt!("The files of the plugin in {} changed since it was loaded: load it again", self.dir.display())))
    }
}

/// The digest of the files of an archive: that of [`Files`] for the same files in a folder.
pub(crate) fn digest_in_archive(files: &[(String, Vec<u8>)]) -> Result<String, String> {
    let mut sorted = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (name, data) in files {
        if name.contains('\\') {
            return Err(tr_fmt!("The plugin has a file whose name is not the same on every system: {}", name));
        }
        // What [`walk`] leaves out.
        if name == SIGNATURE || name.split('/').any(|part| part.eq_ignore_ascii_case(".git")) {
            continue;
        }
        if !seen.insert(name.to_lowercase()) {
            return Err(tr_fmt!("The plugin has two files whose names differ only in upper and lower case: {}", name));
        }
        sorted.insert(name, data);
    }
    let mut all = Digests::new();
    for (name, data) in sorted {
        all.add(name, data.as_slice()).map_err(|e| openecraft_i18n::io_error(&e))?;
    }
    Ok(all.end())
}

fn unread(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e))
}

/// Size and time of every file, by its path below `dir` with `/`.
fn stamps(dir: &Path) -> Result<Stamps, String> {
    let mut out = Stamps::new();
    walk(dir, "", &mut out)?;
    let mut seen = BTreeSet::new();
    if let Some(name) = out.keys().find(|n| !seen.insert(n.to_lowercase())) {
        return Err(tr_fmt!("The plugin has two files whose names differ only in upper and lower case: {}", name));
    }
    Ok(out)
}

fn walk(dir: &Path, below: &str, out: &mut Stamps) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(unread(dir))? {
        let entry = entry.map_err(unread(dir))?;
        let path = entry.path();
        let file_name = entry.file_name();
        // `\` is a letter of a name on some systems and a separator on others.
        let Some(name) = file_name.to_str().filter(|n| !n.contains('\\')) else {
            return Err(tr_fmt!("The plugin has a file whose name is not the same on every system: {}", path.display()));
        };
        // Installing leaves it out, and it changes with every fetch; no program of a plugin starts from it.
        if file_name.eq_ignore_ascii_case(".git") {
            continue;
        }
        let name = format!("{below}{name}");
        // Of the entry itself: a link is not followed.
        let data = path.symlink_metadata().map_err(unread(&path))?;
        if data.is_dir() {
            walk(&path, &format!("{name}/"), out)?;
        } else if !data.is_file() {
            return Err(tr_fmt!("The plugin holds a symbolic link, which cannot be checked: {}", path.display()));
        } else if name != SIGNATURE {
            out.insert(name, Stamp { size: data.len(), changed: data.modified().ok() });
        }
    }
    Ok(())
}

/// The digest of the files `names` of `dir`, which are sorted.
fn digest<'a>(dir: &Path, names: impl Iterator<Item = &'a String>) -> Result<String, String> {
    let mut all = Digests::new();
    for name in names {
        let path = dir.join(name);
        std::fs::File::open(&path).and_then(|file| all.add(name, file)).map_err(unread(&path))?;
    }
    Ok(all.end())
}

/// Makes the digest of files, which come sorted by their names: of each its path, its size and the digest of its content.
/// The lengths come first, so that no two folders give the same bytes.
struct Digests {
    all: Sha256,
    buf: Vec<u8>,
}

impl Digests {
    fn new() -> Digests {
        Digests { all: Sha256::new_with_prefix(FORMAT), buf: vec![0; 64 * 1024] }
    }

    fn add(&mut self, name: &str, mut file: impl Read) -> std::io::Result<()> {
        let (mut content, mut size) = (Sha256::new(), 0u64);
        loop {
            let n = file.read(&mut self.buf)?;
            if n == 0 {
                break;
            }
            content.update(&self.buf[..n]);
            size += n as u64;
        }
        self.all.update((name.len() as u64).to_be_bytes());
        self.all.update(name.as_bytes());
        self.all.update(size.to_be_bytes());
        self.all.update(content.finalize());
        Ok(())
    }

    fn end(self) -> String {
        self.all.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

#[cfg(test)]
mod tests;
