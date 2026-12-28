//! Sheet tools: document pages with embedded files, pictures of title blocks and title
//! blocks from DXF or DWG files.

use super::common::*;
use super::{edit_copy, optional, param, Args, Kind, Tool};
use crate::session::Session;
use openecraft_dwg::dwg;
use openecraft_formats::exporters;
use openecraft_api::output::ADD_TITLE_BLOCK_IMAGE;
use openecraft_core::dxf::{title_block_pictures, Guides};
use openecraft_core::forms::{self, Picture};
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "add_document_page",
        help: tr_const!("Embeds a file (PDF, Office document, image …) as a document page; the PDF export attaches it to the page"),
        params: &[
            param("path", Kind::Str, tr_const!("File to embed")),
            optional("after", Kind::Str, tr_const!("Insert after this page (default: at the end)")),
            optional("description", Kind::Str, tr_const!("Description")),
        ],
        needs_project: true,
        run: add_document_page,
    },
    Tool {
        name: "export_document",
        help: tr_const!("Writes the embedded file of a document page"),
        params: &[PAGE, param("path", Kind::Str, tr_const!("Output file"))],
        needs_project: true,
        run: export_document,
    },
    Tool { name: ADD_TITLE_BLOCK_IMAGE.name, help: ADD_TITLE_BLOCK_IMAGE.help, params: ADD_TITLE_BLOCK_IMAGE.params, needs_project: true, run: add_title_block_image },
    Tool {
        name: "title_block_from_file",
        help: tr_const!("Makes a title block of the project from a DXF or DWG file, or an SVG file title_block_to_file wrote (as title_block_from_dxf, which takes the content of a DXF or SVG file)"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the title block (one of the project's own is replaced)")),
            param("path", Kind::Str, tr_const!("DXF, DWG or SVG file")),
            optional("block", Kind::Str, tr_const!("Block of the drawing that holds the title block (default: the drawing itself)")),
            optional("map", Kind::Str, tr_const!("Attribute tags or texts with their placeholders: TAG={placeholder};… (attributes without one are left out)")),
            optional("area", Kind::Str, tr_const!("Rectangle of the title block in drawing units: x1,y1,x2,y2 (default: the extents of what is read)")),
            optional("scale", Kind::Num, tr_const!("Scale of the drawing: 20 for one at 1:20, whose title block is drawn 20 times its size (default: 1)")),
        ],
        needs_project: true,
        run: title_block_from_file,
    },
    Tool {
        name: "title_block_to_file",
        help: tr_const!("Writes a title block as a DXF, DWG or SVG drawing to change in another program; title_block_from_file reads it back"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the title block")),
            param("path", Kind::Str, tr_const!("Output file: .dwg for a DWG drawing, .svg for an SVG drawing (pictures inside, no guides), else DXF")),
            optional("page", Kind::Str, tr_const!("Page whose frame, placeholders and grid the guides show (default: the first)")),
            optional("frame", Kind::Bool, tr_const!("Draw the page frame and the placeholders as guides, which are not read back (default true)")),
            optional("grid", Kind::Bool, tr_const!("Draw the grid points as guides, which are not read back (default false)")),
            optional("single_file", Kind::Bool, tr_const!("Keep the pictures in the drawing with a box in place of each instead of writing them as files beside it (default false)")),
            exporters::INDEX_COLORS,
            exporters::NO_LINE_WEIGHTS,
            exporters::UTF8,
        ],
        needs_project: true,
        run: title_block_to_file,
    },
];

/// A PNG or JPEG file as a picture of a title block or the project logo.
pub fn read_picture(path: &str) -> Result<Picture, String> {
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    forms::picture(name, &bytes).ok_or_else(|| tr_fmt!("{} is not a PNG or JPEG image", name))
}

fn add_title_block_image(s: &mut Session, a: &Args) -> Result<Value, String> {
    let picture = a.str("path").filter(|p| !p.is_empty()).map(read_picture).transpose()?;
    edit_copy(s, "add_title_block_image", |prj| openecraft_api::builtin::sheets::add_title_block_image(prj, a, picture))
}

/// A DXF, DWG or SVG file by its content: the command of the sheets plugin takes the
/// content of a DXF file, this tool the file.
fn title_block_from_file(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let text = if dwg::is_dwg(&bytes) { dwg::to_dxf(&bytes)? } else { String::from_utf8_lossy(&bytes).into_owned() };
    let mut args = a.0.clone();
    args.remove("path");
    args.insert("content".into(), json!(text));
    let beside = |name: &str| {
        let file = std::path::Path::new(path).parent()?.join(name);
        let found = std::fs::metadata(&file).ok()?;
        let plain = std::path::Path::new(name).components().count() == 1;
        (plain && found.is_file() && found.len() <= openecraft_core::symbol_image::MAX_BYTES as u64).then(|| std::fs::read(&file).ok()).flatten()
    };
    edit_copy(s, "title_block_from_dxf", |prj| openecraft_api::builtin::sheets::title_block_from_dxf_beside(prj, &Args(&args), &beside))
}

/// A title block as a DXF or DWG file, with its pictures as files beside it, or as an SVG file.
fn title_block_to_file(s: &mut Session, a: &Args) -> Result<Value, String> {
    let prj = s.project()?;
    let (name, path) = (a.req("name"), std::path::Path::new(a.req("path")));
    if !forms::names(prj).iter().any(|n| n == name) {
        return Err(tr_fmt!("No title block named {}", name));
    }
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
        let form = forms::find(prj, name);
        super::write_output(path, openecraft_core::title_block_svg::title_block_svg(&form.name, &form.items).as_bytes())?;
        return Ok(json!({ "path": path.display().to_string(), "pictures": [] }));
    }
    let page = a.str("page").map_or(Ok(0), |p| page_index(prj, p))?;
    let on = |key: &str, default: bool| a.value(key).and_then(Value::as_bool).unwrap_or(default);
    let form = forms::find(prj, name);
    let guides = Some(Guides { prj, page, frame: on("frame", true), grid: on("grid", false) });
    let pictures = if on("single_file", false) {
        Vec::new()
    } else {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        // A file of another content is never replaced.
        let taken = |name: &str, bytes: &[u8]| {
            let file = path.with_file_name(name);
            file.exists() && std::fs::read(&file).map_or(true, |found| found != bytes)
        };
        title_block_pictures(&form.items, &stem, taken)
    };
    let content = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dwg")) {
        dwg::title_block_dwg(&form.items, &pictures, guides)?
    } else {
        dwg::title_block_dxf_2004(&form.items, &pictures, guides, exporters::dxf_style(a))?.into_bytes()
    };
    let write = |file: &std::path::Path, bytes: &[u8]| super::write_output(file, bytes);
    for picture in &pictures {
        write(&path.with_file_name(&picture.name), &picture.bytes)?;
    }
    write(path, &content)?;
    let names: Vec<&str> = pictures.iter().map(|p| p.name.as_str()).collect();
    Ok(json!({ "path": path.display().to_string(), "pictures": names }))
}

fn add_document_page(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    edit_copy(s, "add_document_page", |prj| {
        let after = match a.str("after") {
            Some(n) => page_index(prj, n)?,
            None => prj.pages.len() - 1,
        };
        let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let i = openecraft_core::ops::add_document_page(prj, after, file, &bytes);
        if let Some(d) = a.str("description") {
            prj.pages[i].description = d.into();
        }
        let mut v = page_json(&prj.pages[i]);
        v["bytes"] = json!(bytes.len());
        Ok(v)
    })
}

fn export_document(s: &mut Session, a: &Args) -> Result<Value, String> {
    let prj = s.project()?;
    let pg = &prj.pages[page_index(prj, a.req("page"))?];
    let doc = pg.graphics().document().ok_or_else(|| tr_fmt!("Page {} has no embedded document", pg.name))?;
    let bytes = doc.bytes()?;
    let path = a.req("path");
    super::write_output(path, &bytes)?;
    Ok(json!({ "path": path, "name": doc.name, "bytes": bytes.len() }))
}

#[cfg(test)]
mod tests;
