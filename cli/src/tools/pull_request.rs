//! Pull requests of a project's own git repository (roadmap 3.17): the pages that look different since a git revision,
//! with their pictures, and the GitHub workflow `setup_git --workflow` writes, which checks the project and shows them.

use super::files::OnDisk;
use super::management::write;
use super::{optional, param, Args, Kind, Tool};
use crate::mcp::resolve;
use crate::session::Session;
use openecraft_core::document::base64_encode;
use openecraft_core::fsys::{display_path, FileSystem, Native};
use openecraft_core::model::Project;
use openecraft_core::plotstyle::OutputMode;
use openecraft_core::store::{is_split_index, layout};
use openecraft_core::structure::page_full_name;
use openecraft_core::xml::esc;
use openecraft_formats::page_image;
use openecraft_git::pages::{compare, Drawn};
use openecraft_git::setup::{self, WorkflowState};
use openecraft_git::{commit_of, project_at};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::path::Path;

pub static TOOLS: &[Tool] = &[Tool {
    name: "changed_pages",
    help: tr_const!("Compares the pages of a project folder or split project with a git revision: lists the pages that look different, also through a change of a device or a title block, the new and the removed ones. With output it writes them as pages.html (a picture of each) and changes.md (the list for a comment)"),
    params: &[
        param("since", Kind::Str, tr_const!("Git revision the pages are compared with, e.g. origin/main")),
        optional("output", Kind::Str, tr_const!("Folder for pages.html and changes.md")),
    ],
    needs_project: true,
    run: changed_pages,
}];

/// Most pages `changes.md` names: a comment of GitHub takes 65,536 characters.
const NAMED: usize = 100;

/// Writes the workflow for the project in `dir` unless its repository has one: what became of it.
pub(super) fn write_workflow(dir: &Path, root: Option<&Path>) -> Result<Value, String> {
    let on = OnDisk::named(dir)?;
    let file = setup::workflow_file(&on.dir)?;
    let shown = display_path(&file);
    if let Some(root) = root.filter(|root| !file.starts_with(resolve(root))) {
        return Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, format!("{shown} is outside {}, the folder this MCP server may use (OPENECRAFT_MCP_ROOT)", root.display())));
    }
    let state = setup::write_workflow(&on.dir, &on.opener.file_name().unwrap_or_default().to_string_lossy())?;
    let mut out = json!({ "file": shown, "written": state == WorkflowState::Written });
    if state == (WorkflowState::Kept { same: false }) {
        out["note"] = tr("The workflow differs from the template of this version and was kept: remove the file and run this again for a new one").into();
    }
    Ok(out)
}

/// `text` as code in Markdown, where it is no link, mention or HTML, whatever it holds.
fn code(text: &str) -> String {
    let text: String = text.chars().map(|c| if c == '`' || c.is_control() { ' ' } else { c }).take(200).collect();
    format!("`{text}`")
}

/// The list of the pages for a comment or a summary (Markdown).
fn list(changed: &[String], removed: &[String], problem: Option<&str>) -> String {
    let mut out = String::new();
    for (title, names) in [(changed_title(changed), changed), (tr_fmt!("Removed pages: {}", removed.len()), removed)] {
        if names.is_empty() && !out.is_empty() {
            continue;
        }
        out.push_str(&format!("**{title}**\n\n"));
        out.extend(names.iter().take(NAMED).map(|name| format!("- {}\n", code(name))));
        if names.len() > NAMED {
            out.push_str(&format!("- {}\n", tr_fmt!("{} more", names.len() - NAMED)));
        }
        out.push('\n');
    }
    out.extend(problem.map(|p| format!("{}\n", code(p))));
    out
}

fn changed_title(changed: &[String]) -> String {
    tr_fmt!("Pages that look different: {}", changed.len())
}

fn changed_pages(s: &mut Session, a: &Args) -> Result<Value, String> {
    s.plugins.may_export()?;
    let entry = s.path.clone().filter(|p| layout::is_manifest(p) || is_split_index(p)).ok_or_else(|| tr("The project is not a project folder or split project"))?;
    let dir = entry.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = entry.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let since = commit_of(dir, a.req("since"))?;
    // A project damaged there, which this state may repair, or not there yet: every page is listed.
    let (before, problem) = match project_at(dir, &name, &since, true) {
        Ok(before) => (before.unwrap_or_default(), None),
        Err(e) => (Project::default(), Some(tr_fmt!("The project cannot be read at {}, so every page is listed: {}", a.req("since"), e))),
    };
    let output = a.str("output").map(Path::new);
    let prj = s.project()?;
    let png = page_image::Style::new(page_image::Format::Png, page_image::DEFAULT_WIDTH, OutputMode::Colour, None, None)?;
    let [old, new] = [&before, prj].map(|prj| Drawn::new(prj, |prj| s.plugins.reports_of(prj)));
    let (mut changed, mut removed, mut pictures) = (Vec::new(), Vec::new(), String::new());
    for pair in compare(&old, &new, |_| true) {
        let Some(page) = pair.after else {
            removed.extend(pair.before.map(|page| page_full_name(&before.pages[page])));
            continue;
        };
        let name = page_full_name(&new.project().pages[page]);
        if output.is_some() {
            let title = esc(&name);
            // A page that cannot be drawn does not take the others with it.
            let picture = match new.with(|prj, an| page_image::picture(prj, an, page, png)) {
                Ok(picture) => format!("<img alt=\"{title}\" src=\"data:image/png;base64,{}\">", base64_encode(&picture)),
                Err(e) => format!("<p>{}</p>", esc(&e)),
            };
            pictures.push_str(&format!("<h2>{title}</h2>\n{picture}\n"));
        }
        changed.push(name);
    }
    if let Some(folder) = output {
        let (lang, title) = (openecraft_i18n::lang().code(), esc(&changed_title(&changed)));
        let style = "body { font-family: sans-serif } img { max-width: 100%; border: 1px solid #ccc }";
        let html = format!("<!DOCTYPE html>\n<html lang=\"{lang}\">\n<meta charset=\"utf-8\">\n<title>{title}</title>\n<style>{style}</style>\n<h1>{title}</h1>\n{pictures}</html>\n");
        Native.create_dir_all(folder).map_err(|e| tr_fmt!("Cannot write {}: {}", folder.display(), openecraft_i18n::io_error(&e)))?;
        write(&folder.join("pages.html"), html.as_bytes())?;
        write(&folder.join("changes.md"), list(&changed, &removed, problem.as_deref()).as_bytes())?;
    }
    let mut out = json!({ "since": since, "changed": changed, "removed": removed });
    if let Some(problem) = problem {
        out["note"] = problem.into();
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
