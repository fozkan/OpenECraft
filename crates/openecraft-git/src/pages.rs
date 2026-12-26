//! The pages of two states of a project that look different, as drawn: `changed_pages` of the command line and the page
//! pictures of the Git pane. Which states there are to choose from: [`branches`] and [`commits`].

use crate::repo::{git, offline};
use openecraft_core::analysis::Analysis;
use openecraft_core::ext::Report;
use openecraft_core::model::Project;
use openecraft_core::svg::page_svg_with;
use openecraft_core::translation::translated;
use openecraft_i18n::{with_lang, Lang};
use std::collections::HashMap;
use std::path::Path;

/// A project in its source language with its analysis, as the exports draw it.
pub struct Drawn {
    prj: Project,
    an: Analysis,
    lang: Lang,
}

impl Drawn {
    /// `reports`: those of the project, from the registry of the program.
    pub fn new(prj: &Project, reports: impl FnOnce(&Project) -> Vec<Report>) -> Drawn {
        let lang = Lang::from_code(&prj.languages.source).unwrap_or(Lang::En);
        let prj = translated(prj, &prj.languages.source);
        let an = with_lang(lang, || {
            let mut an = Analysis::build(&prj);
            an.set_reports(reports(&prj));
            an
        });
        Drawn { prj, an, lang }
    }

    /// `f` with the project and its analysis, the texts it generates in the language of the project.
    pub fn with<R>(&self, f: impl FnOnce(&Project, &Analysis) -> R) -> R {
        with_lang(self.lang, || f(&self.prj, &self.an))
    }

    pub fn project(&self) -> &Project {
        &self.prj
    }
}

/// A page that looks different, by its place in each of the two projects: none where it is not there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub before: Option<usize>,
    pub after: Option<usize>,
}

/// The pages of `after` that look different from those of `before` or are new, then the removed ones. `go_on` is asked
/// before each page of `after`, with its place; a no ends the comparison there.
pub fn compare(before: &Drawn, after: &Drawn, mut go_on: impl FnMut(usize) -> bool) -> Vec<Pair> {
    let old: HashMap<u64, usize> = before.prj.pages.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
    let svg = |of: &Drawn, page: usize| of.with(|prj, an| page_svg_with(prj, an, page));
    let mut pairs = Vec::new();
    for (i, page) in after.prj.pages.iter().enumerate() {
        if !go_on(i) {
            return pairs;
        }
        let was = old.get(&page.id).copied();
        // A document page draws only the name and size of its file.
        let same = was.is_some_and(|was| before.prj.pages[was].graphics().document() == page.graphics().document() && svg(before, was) == svg(after, i));
        if !same {
            pairs.push(Pair { before: was, after: Some(i) });
        }
    }
    let gone = before.prj.pages.iter().enumerate().filter(|(_, p)| !after.prj.pages.iter().any(|q| q.id == p.id));
    pairs.extend(gone.map(|(i, _)| Pair { before: Some(i), after: None }));
    pairs
}

/// The branches of the repository around `dir` and those of its remotes as of the last fetch, as revisions.
pub fn branches(dir: &Path) -> Result<Vec<String>, String> {
    let out = offline(|| git(dir, &["for-each-ref", "--format=%(refname:short)%00%(symref)", "refs/heads", "refs/remotes"], None))?;
    // A reference to another one (origin/HEAD) is no branch of its own.
    let own = |line: &str| line.split_once('\0').filter(|(_, other)| other.is_empty()).map(|(name, _)| name.to_string());
    Ok(String::from_utf8_lossy(&out).lines().filter_map(own).collect())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    /// As git shortens it.
    pub id: String,
    /// The day of the commit (`YYYY-MM-DD`).
    pub day: String,
    /// The first line of its message.
    pub title: String,
}

/// The last `count` commits of HEAD, the newest first; an error where there is none.
pub fn commits(dir: &Path, count: usize) -> Result<Vec<Commit>, String> {
    // A setting of the repository can have git check the signatures, with a program it names too.
    let args = ["log", "--no-show-signature", "--encoding=UTF-8", "-z", "-n", &count.to_string(), "--format=%h %cs %s", "HEAD", "--"];
    let out = offline(|| git(dir, &args, None))?;
    let commit = |line: &str| {
        let mut fields = line.splitn(3, ' ').map(str::to_string);
        Some(Commit { id: fields.next()?, day: fields.next()?, title: fields.next()? })
    };
    Ok(String::from_utf8_lossy(&out).split('\0').filter_map(commit).collect())
}

#[cfg(test)]
mod tests;
