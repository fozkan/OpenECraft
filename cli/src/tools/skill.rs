//! The agent skill set (`skill/` of the repository, roadmap 3.21) written out of the program, for an agent without the
//! repository: the texts and scripts are embedded, the schemas made as `file_schemas` makes them (the tests keep both equal
//! to the files of the repository).

use super::{param, refuse_project, write_output, Args, Kind, Tool};
use crate::mcp::resolve;
use crate::session::Session;
use openecraft_core::fsys;
use openecraft_core::model::Project;
use openecraft_i18n::{io_error, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::path::Path;

pub static TOOLS: &[Tool] = &[Tool {
    name: "skill",
    help: tr_const!("Writes the agent skill of this version of the program into a folder: the steps to edit the files of a project by hand (SKILL.md), a context file with an example and a JSON Schema per kind of file, and the scripts that validate a project. Run it again after an update: files of the skill that differ are replaced, your changes in them too, and named in replaced. Other files stay; those in the folders of the skill are named in other. Refused when files with the names of the skill are there without it"),
    params: &[param("path", Kind::Str, tr_const!("Folder of the skill, made if it is missing, for example .claude/skills/openecraft-project-files"))],
    needs_project: false,
    run: skill,
}];

macro_rules! embedded {
    ($($name:literal),* $(,)?) => { &[$(($name, include_str!(concat!("../../../skill/", $name)))),*] };
}

/// The files of the skill but its schemas. `SKILL.md` first: a run that was stopped finds its folder again by it.
const FILES: &[(&str, &str)] = embedded![
    "SKILL.md",
    "files/client.md",
    "files/graphics.md",
    "files/library-item.md",
    "files/page.md",
    "files/part.md",
    "files/project.md",
    "files/record-group.md",
    "files/record.md",
    "scripts/validate-examples.sh",
    "scripts/validate.ps1",
    "scripts/validate.sh",
];

/// The line of `SKILL.md` that tells a folder of the skill, of any version, from another one.
const NAME: &str = "name: openecraft-project-files";

/// Name and text of every file of the skill, with the line ends of the repository.
fn files() -> Result<Vec<(String, String)>, String> {
    let texts = FILES.iter().map(|(name, text)| (name.to_string(), text.replace("\r\n", "\n")));
    let schemas = super::files::schemas(&Project::default())?.into_iter().map(|(kind, text)| (format!("schemas/{kind}.schema.json"), text));
    Ok(texts.chain(schemas).collect())
}

fn skill(_: &mut Session, a: &Args) -> Result<Value, String> {
    let dir = resolve(Path::new(a.req("path")));
    let files = files()?;
    let text_of = |path: &Path| match std::fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(tr_fmt!("Cannot read {}: {}", fsys::display_path(path), io_error(&e))),
    };
    let ours = text_of(&dir.join("SKILL.md"))?.is_some_and(|text| text.lines().any(|line| line == NAME));
    // Everything is looked at before a file is written.
    let (mut write, mut replaced, mut refused) = (Vec::new(), Vec::new(), Vec::new());
    for (name, text) in &files {
        let path = dir.join(name);
        refuse_project(&path)?;
        let there = text_of(&path)?;
        // Not through a link that leads out of the folder.
        if !resolve(&path).starts_with(&dir) || there.is_some() && !ours {
            refused.push(name.as_str());
        } else if there.as_ref() != Some(text) {
            if there.is_some() {
                replaced.push(name);
            }
            write.push((path, text));
        }
    }
    if !refused.is_empty() {
        return Err(tr_fmt!("Nothing was written: {} already has other files with the names of the skill, or links that lead out of it ({}). Choose another folder", fsys::display_path(&dir), refused.join(", ")));
    }
    for (path, text) in &write {
        let parent = path.parent().unwrap_or(&dir);
        std::fs::create_dir_all(parent).map_err(|e| tr_fmt!("Cannot write {}: {}", fsys::display_path(parent), io_error(&e)))?;
        write_output(path, text)?;
    }
    // What an older version had or somebody added: left there, but named.
    let mut other = Vec::new();
    for folder in ["files", "scripts", "schemas"] {
        for entry in std::fs::read_dir(dir.join(folder)).into_iter().flatten().flatten() {
            let name = format!("{folder}/{}", entry.file_name().to_string_lossy());
            if !files.iter().any(|(file, _)| *file == name) {
                other.push(name);
            }
        }
    }
    other.sort();
    // The scripts run the program of OPENECRAFT_CLI: an MCP bundle puts none on the path.
    let program = std::env::current_exe().map(|p| fsys::display_path(&p)).unwrap_or_default();
    Ok(json!({ "path": fsys::display_path(&dir), "program": program, "files": files.len(), "written": write.len(), "replaced": replaced, "other": other }))
}

#[cfg(test)]
mod tests;
