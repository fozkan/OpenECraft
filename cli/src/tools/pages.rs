//! Page tools: list, show, add, change and delete pages.

use super::common::*;
use super::{edit_copy, optional, param, Args, Kind, Tool};
use crate::session::Session;
use openecraft_dwg::dwg;
use openecraft_pdf::pdf_comments;
use openecraft_dxf::dxf_import;
use openecraft_core::{model::Project, ref_drawing};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "import_dxf",
        help: tr_const!("Imports a DXF drawing as graphics (lines, arcs, texts, blocks) on a new schematic page"),
        params: &[
            param("path", Kind::Str, tr_const!("DXF file")),
            optional("after", Kind::Str, tr_const!("Insert after this page (default: at the end)")),
            optional("description", Kind::Str, tr_const!("Description")),
            optional("fit", Kind::Bool, tr_const!("Scale drawings down that do not fit on the page (default: true)")),
            optional("symbols", Kind::Bool, tr_const!("Turn blocks into symbols and their attributes into device tag and properties (default: false)")),
            optional("attributes", Kind::Str, tr_const!("Attribute mapping for symbols, e.g. NAME=tag,DESC=function_text,PN=part,RATING=device.technical (default: TAG/NAME to the tag, DESC to the function text, …)")),
            optional("dry_run", Kind::Bool, tr_const!("Only show what the import would add and change: page, symbols and devices (default: false)")),
        ],
        needs_project: true,
        run: import_drawing,
    },
    Tool {
        name: "import_dwg",
        help: tr_const!("Imports a DWG drawing (AutoCAD R12 … 2018) as graphics (lines, arcs, texts, blocks) on a new schematic page"),
        params: &[
            param("path", Kind::Str, tr_const!("DWG file")),
            optional("after", Kind::Str, tr_const!("Insert after this page (default: at the end)")),
            optional("description", Kind::Str, tr_const!("Description")),
            optional("fit", Kind::Bool, tr_const!("Scale drawings down that do not fit on the page (default: true)")),
            optional("symbols", Kind::Bool, tr_const!("Turn blocks into symbols and their attributes into device tag and properties (default: false)")),
            optional("attributes", Kind::Str, tr_const!("Attribute mapping for symbols, e.g. NAME=tag,DESC=function_text,PN=part,RATING=device.technical (default: TAG/NAME to the tag, DESC to the function text, …)")),
            optional("dry_run", Kind::Bool, tr_const!("Only show what the import would add and change: page, symbols and devices (default: false)")),
        ],
        needs_project: true,
        run: import_drawing,
    },
    Tool {
        name: "add_reference_drawing",
        help: tr_const!("Puts a DXF or DWG drawing of another trade under a page or a level as a reference drawing: linked to the file, kept as an embedded copy, placed by the drawing's origin at the page's scale"),
        params: &[
            param("path", Kind::Str, tr_const!("DXF or DWG file")),
            optional("page", Kind::Str, tr_const!("Page to put it under")),
            optional("building", Kind::Str, tr_const!("Building (location, e.g. +B1)")),
            optional("level", Kind::Str, tr_const!("Level: its name or number (1 = the lowest)")),
            optional("name", Kind::Str, tr_const!("Name (default: the name of the file)")).no_file(),
        ],
        needs_project: true,
        run: add_reference_drawing,
    },
    Tool {
        name: "reload_reference_drawings",
        help: tr_const!("Reads the linked files of reference drawings again: their drawing is replaced, the placement and the layers switched stay"),
        params: &[
            optional("reference", Kind::Str, tr_const!("Reference drawing: its id, or its name if no other has it (default: all)")),
            optional("changed", Kind::Bool, tr_const!("Only those whose file changed since it was read (default: false)")),
        ],
        needs_project: true,
        run: reload_reference_drawings,
    },
    Tool {
        name: "import_pdf_comments",
        help: tr_const!("Imports the comments a reviewer made in a PDF export of the project (notes, text boxes, highlights, shapes, replies) into the review layer; comments imported before are skipped"),
        params: &[
            param("path", Kind::Str, tr_const!("PDF file with comments")),
            optional("author", Kind::Str, tr_const!("Author of comments without one (default: the setting project.identity, else the user name)")),
        ],
        needs_project: true,
        run: import_pdf_comments,
    },
];

fn import_pdf_comments(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let author = a.str("author").map(String::from).unwrap_or_else(|| openecraft_core::settings::signer(&[], &openecraft_core::settings::account_name()));
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let r = edit_copy(s, "import_pdf_comments", |prj| pdf_comments::import(prj, &bytes, &author, &openecraft_core::settings::default_names(), &openecraft_parts::date_from_unix(secs)))?;
    Ok(json!({ "comments": r.comments, "replies": r.replies, "markups": r.markups, "skipped": r.skipped, "outside": r.outside }))
}

/// The folder the linked files of the open project are found relative to.
fn base_folder(s: &Session) -> Option<std::path::PathBuf> {
    s.path.as_deref().and_then(ref_drawing::base_folder)
}

/// Runs the command `name` of the plugin `sheets` with `args`.
fn run_sheets(s: &mut Session, name: &str, args: Value) -> Result<Value, String> {
    let command = s.plugins.command(name).cloned().ok_or_else(|| tr("The plugin Sheets is switched off").to_string())?;
    s.run_command(&command, args.as_object().unwrap_or(&serde_json::Map::new()))
}

/// Reads the file and runs `insert_reference_drawing` on its drawing.
fn add_reference_drawing(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = std::path::Path::new(a.req("path"));
    let (dxf, modified, size) = dwg::read_linked(path)?;
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let file = ref_drawing::stored_path(&full, base_folder(s).as_deref());
    let mut args = json!({ "dxf": dxf, "file": file, "modified": modified, "size": size });
    for key in ["page", "building", "level", "name"] {
        if let Some(v) = a.str(key) {
            args[key] = json!(v);
        }
    }
    run_sheets(s, "insert_reference_drawing", args)
}

/// Reads the linked files again and runs `update_reference_drawing` for each.
fn reload_reference_drawings(s: &mut Session, a: &Args) -> Result<Value, String> {
    let folder = base_folder(s);
    let prj = s.project()?;
    let only = match a.str("reference") {
        Some(key) => Some(openecraft_api::builtin::sheets::ref_arg(prj, key)?),
        None => None,
    };
    // The kind of an error is taken where it happens: the commands that follow forget it.
    let coded = |e: String| (openecraft_api::kind_of(&e), e);
    let todo: Vec<_> = ref_drawing::all(prj)
        .into_iter()
        .filter(|(_, r)| only.is_none_or(|id| id == r.id))
        .map(|(_, r)| {
            let file = ref_drawing::file_path(r, folder.as_deref());
            // A refused file is not looked at: whether it changed stays unknown and its error is always listed.
            if let Some(Err(e)) = file.as_deref().map(|f| s.may_use(f)) {
                return (r.id, r.name.clone(), Err(coded(e)), true);
            }
            let (modified, size) = file.as_deref().map_or((0, 0), dwg::file_stamp);
            let file = file.ok_or_else(|| tr_fmt!("The reference drawing {} has no linked file", r.name)).map_err(coded);
            (r.id, r.name.clone(), file, ref_drawing::changed(r, modified, size))
        })
        .collect();
    let mut out = Vec::new();
    for (id, name, file, changed) in todo {
        if a.flag("changed") && !changed {
            continue;
        }
        let read = file.and_then(|f| dwg::read_linked(&f).map_err(coded));
        match read.and_then(|(dxf, modified, size)| run_sheets(s, "update_reference_drawing", json!({ "reference": id.to_string(), "dxf": dxf, "modified": modified, "size": size })).map_err(coded)) {
            Ok(v) => out.push(v),
            Err((kind, e)) => out.push(json!({ "id": id, "name": name, "code": kind.code(), "error": e })),
        }
    }
    Ok(json!(out))
}

/// `import_dxf` and `import_dwg`: the format is told apart by the content.
/// With `dry_run` the rows of what the import would change (`interchange::Proposal`, applied as
/// a whole), the project stays as it is.
fn import_drawing(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let step = if dwg::is_dwg(&bytes) { "import_dwg" } else { "import_dxf" };
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let description = a.str("description").map(String::from).unwrap_or_else(|| file.rsplit_once('.').map(|x| x.0).unwrap_or(file).to_string());
    let fit = a.0.get("fit").and_then(Value::as_bool).unwrap_or(true);
    let symbols = match (a.0.get("symbols").and_then(Value::as_bool).unwrap_or(false), a.str("attributes")) {
        (_, Some(map)) => Some(dxf_import::AttMap::parse(map)?),
        (true, None) => Some(dxf_import::AttMap::default()),
        (false, None) => None,
    };
    let opts = dxf_import::DxfOptions { fit, symbols };
    let after = |prj: &Project| match a.str("after") {
        Some(n) => page_index(prj, n),
        None => Ok(prj.pages.len() - 1),
    };
    if a.flag("dry_run") {
        let prj = s.project()?;
        let p = dwg::propose_drawing(prj, &bytes, &description, after(prj)?, opts)?;
        return serde_json::to_value(p).map_err(|e| e.to_string());
    }
    edit_copy(s, step, |prj| {
        let after = after(prj)?;
        let r = dwg::import_drawing(prj, &bytes, &description, after, opts)?;
        let mut v = page_json(&prj.pages[r.page]);
        v["lines"] = json!(r.lines);
        v["shapes"] = json!(r.shapes);
        v["texts"] = json!(r.texts);
        v["symbols"] = json!(r.symbols);
        v["layers"] = json!(r.layers);
        v["scale"] = json!(r.scale);
        v["source_bounds"] = json!({ "min": r.source_min, "max": r.source_max });
        v["page_origin"] = json!(r.page_origin);
        v["not_imported"] = json!(r.skipped);
        Ok(v)
    })
}

#[cfg(test)]
mod tests;
