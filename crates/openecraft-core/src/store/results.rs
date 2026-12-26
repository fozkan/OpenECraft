//! The results cache of a project folder (roadmap 2.11, plan 2.4 PR E6):
//! `.cache/results/results-<key>.bin`, results of the analysis kept from one open to the next.
//! The file is one of the open cache (`super::cache`): the same header (build, layouts, folder),
//! the hash keyed by a secret of the user, one file per user, written by the same writer beside
//! the window; a cache that does not fit is a miss, never an error.
//!
//! What it holds is named by the hash of everything it was made of ([`Keys`]), so nothing in it
//! can be stale: a result whose name is not asked for is not used, and the next write drops it.
//! The bytes are the caller's (`openecraft-session`, module `results`, which decides what is kept).

use super::cache::{self, Context, Write, CODEC, DIR};
use super::layout::FOLDER_LAYOUT;
use crate::fsys::Fs;
use crate::model::{graphics_apart, PageList, Project};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"OECRSLT\0";

/// Results by name.
pub type Results = BTreeMap<String, Vec<u8>>;

/// The results cache of the user in a project folder (`ProjectFolderStore::results`).
#[derive(Clone, Debug)]
pub struct Place {
    fs: Fs,
    dir: PathBuf,
    ctx: Context,
}

impl Place {
    pub(super) fn new(fs: Fs, dir: &Path, ctx: Context) -> Place {
        Place { fs, dir: dir.to_path_buf(), ctx }
    }

    /// The cache file in the project folder.
    pub fn file(&self) -> String {
        format!("{DIR}/results/results-{}.bin", self.ctx.name())
    }

    /// The results kept; none from a cache that does not fit.
    pub fn read(&self) -> Results {
        match cache::read_container(&*self.fs, &self.dir, &self.ctx, FOLDER_LAYOUT, &self.file(), MAGIC) {
            Ok(read) => read.parts.into_iter().map(|(name, at)| (name, read.bytes[at].to_vec())).collect(),
            Err(why) => {
                cache::log(&self.dir, &format!("no results: {why}"));
                Results::new()
            }
        }
    }

    /// The write of what `results` gives (none: nothing is written) in place of those kept, for
    /// `cache::submit_to`. They are made where the write runs.
    pub fn write(&self, results: impl FnOnce() -> Option<Results> + Send + 'static) -> Write {
        let place = self.clone();
        // Numbered apart from the writes of the open cache, which it must not stop.
        Write::new(&*self.fs, &self.dir.join(DIR).join("results"), move |stop| {
            if stop() {
                return Err(cache::STOPPED.into());
            }
            let Some(results) = results() else { return Ok(false) };
            let parts: Vec<(&str, &[u8])> = results.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice())).collect();
            cache::write_container(&*place.fs, &place.dir, &place.ctx, FOLDER_LAYOUT, &place.file(), MAGIC, CODEC, &parts, stop)?;
            Ok(true)
        })
    }
}

/// The names of what the queries read of a project, by content: equal keys, equal inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keys {
    /// The whole project.
    pub project: String,
    /// Each page with the symbols of the project, in the order of the pages.
    pub pages: Vec<String>,
}

impl Keys {
    /// The keys of `prj`; `around` is everything else the results depend on (the language, the
    /// settings of the computer). None for a project that cannot be written.
    pub fn of(prj: &Project, around: &str) -> Option<Keys> {
        let mut rest = prj.without_pages();
        // The pages of the revisions apart, on all threads: often more than those of the project.
        let revisions: Vec<_> = rest.revisions.iter_mut().map(|r| std::mem::take(&mut r.pages)).collect();
        let revisions: Vec<Vec<blake3::Hash>> = revisions.iter().map(|r| pages(&r.0)).collect::<Option<_>>()?;
        let pages = pages(&prj.pages)?;
        let symbols = hash(&(around, &prj.symbols))?;
        let mut whole = blake3::Hasher::new();
        whole.update(symbols.as_bytes());
        whole.update(hash(&rest)?.as_bytes());
        for list in revisions.iter().chain([&pages]) {
            whole.update(&(list.len() as u64).to_le_bytes());
            list.iter().for_each(|page| {
                whole.update(page.as_bytes());
            });
        }
        let pages = pages.iter().map(|page| blake3::Hasher::new().update(symbols.as_bytes()).update(page.as_bytes()).finalize().to_hex().to_string()).collect();
        Some(Keys { project: whole.finalize().to_hex().to_string(), pages })
    }
}

/// The hash of each page: what it holds, and its drawing. That of a page on disk is known by the
/// hash of its graphics file, which is not read; none with one whose file could not be read.
fn pages(pages: &PageList) -> Option<Vec<blake3::Hash>> {
    crate::parallel::par_map(pages.as_arcs(), |page| match page.graphics_on_disk().filter(|cell| cell.failed().is_none()) {
        Some(cell) => graphics_apart(|| hash(&(cell.file_hash(), &**page))),
        None => hash(&("", &**page)),
    })
    .into_iter()
    .collect()
}

/// The hash of `value` as JSON.
fn hash(value: &impl Serialize) -> Option<blake3::Hash> {
    let mut out = std::io::BufWriter::with_capacity(1 << 16, blake3::Hasher::new());
    serde_json::to_writer(&mut out, value).ok()?;
    out.flush().ok()?;
    Some(out.get_ref().finalize())
}

#[cfg(test)]
mod tests;
