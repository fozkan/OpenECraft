//! The built-in exports that need this crate (PDF, DXF and DWG and the exchange files of the panel layout
//! and the harnesses in 3D, SolidCraft among them) as registry entries ([`Exporter`]). [`builtin`] is the whole list of
//! `openecraft_core::exporters::builtin` with them at their places in File › Export.

use crate::page_files;
use crate::page_image::{self, Format, Style, DEFAULT_WIDTH, QUALITIES, WIDTHS};
use openecraft_core::exporters::{marked, output, page_index, pages, selected_pages, text, with_harnesses, with_layout, HARNESSES, OUTPUT, PAGE, PAGES, PAGE_OPT, REVISION_SINCE, REVISION_STYLE, ROOM, WORKING_SECTION};
use openecraft_core::charset::{Changed, Charset};
use openecraft_core::frame::Paper;
use openecraft_core::ext::{Export, Exported, Exporter, Registry};
use openecraft_core::params::{optional, optional_values, Args, Kind, Param};
use openecraft_core::render::{lighting_report, Draw};
use openecraft_harness_formats::wire_machines;
use openecraft_i18n::{tr, tr_const, tr_fmt};

const FILE: Param = optional("file", Kind::Str, tr_const!("File name written into the file header"));
const PDFA: Param = optional("pdfa", Kind::Bool, tr_const!("PDF/A-3b for archiving (fonts embedded, XMP metadata, sRGB output intent)"));
const SHEETS: Param = optional("sheets", Kind::Bool, tr_const!("A paper space layout per page (AutoCAD 2004) instead of the pages side by side in model space"));
const EXPLODE: Param = optional("explode", Kind::Bool, tr_const!("Symbols as single lines and texts instead of blocks with their device tags and connection points as attributes"));
const FOLDERS: Param = optional("folders", Kind::Bool, tr_const!("A folder per structure identifier of the page tree, e.g. =A1 with +CAB1 in it"));
const HARNESS_OPT: Param = optional("harness", Kind::Str, tr_const!("Harness tag, e.g. -WH1 (default: the only harness of the project)"));
const ALL_SYMBOLS: Param = optional("all", Kind::Bool, tr_const!("All symbols of the library instead of those the project uses"));
const REFERENCE: Param = optional("reference", Kind::Str, tr_const!("Reference drawing (name or id): the page that has it in its coordinates, for the other trade to take in as an external reference"));
const WITH_REFERENCE: Param = optional("with_reference", Kind::Bool, tr_const!("With the reference drawings themselves (with reference)"));
const WIDTH: Param = optional("width", Kind::Int, tr_const!("Width of the picture in pixels, 100 to 10000 (default: 2000)")).range(*WIDTHS.start(), *WIDTHS.end());
const TYPE: Param = optional_values("type", tr_const!("File type of the pictures: png (default), jpg, bmp, gif or tiff"), &Format::KEYS);
const DEPTH: Param = optional("depth", Kind::Int, tr_const!("Colour depth in bits: 24 (default; a GIF has up to 256 colours instead), 8 (grey) or 1 (black and white, not for JPG)"));
const QUALITY: Param = optional("quality", Kind::Int, tr_const!("Quality of a JPG, 1 to 100 (default: 90)")).range(*QUALITIES.start(), *QUALITIES.end());
const PAPER: Param = optional_values("paper", tr_const!("Paper format every page is scaled to (default: the format of its plot frame)"), &["A0", "A1", "A2", "A3", "A4", "Letter", "Legal", "Tabloid"]);
const MARGIN: Param = optional("margin", Kind::Num, tr_const!("Margin around the page in mm, with paper (default: 10)"));
const LAYERS: Param = optional("layers", Kind::Bool, tr_const!("Layers a viewer can switch (one per drawing layer or kind of line)"));


/// What writes a wire machine list with the names and markings in the characters given.
type WireMachine = fn(&openecraft_core::model::Project, &openecraft_core::analysis::Analysis, Option<&str>, Option<&Charset>) -> Result<(String, Vec<Changed>), String>;

/// A wire machine list with the names and markings in the characters of the argument `charset`
/// (an export profile), else as the project has them; and those that changed.
fn wire_machine(accepts: fn() -> Charset, f: WireMachine) -> impl Fn(&openecraft_core::model::Project, &openecraft_core::analysis::Analysis, &Args) -> Result<Exported, String> + Send + Sync + 'static {
    move |prj, an, a| {
        with_harnesses(prj)?;
        let charset = a.value(openecraft_core::interchange::CHARSET).map(|_| openecraft_core::interchange::charset_of(a, accepts()));
        let (text, changed) = f(prj, an, a.str("harness"), charset.as_ref())?;
        Ok(Exported { content: Export::Text(text), changed })
    }
}

/// What draws a sheet of the lighting report.
type Sheet<'a> = Box<dyn Fn(&mut dyn Draw) + 'a>;

/// The page and the reference drawing of the option `reference`, if given.
fn in_reference(prj: &openecraft_core::model::Project, a: &Args) -> Result<Option<(usize, u64)>, String> {
    let Some(key) = a.str("reference").filter(|k| !k.trim().is_empty()) else { return Ok(None) };
    let page = match a.str("page") {
        Some(_) => pages(prj, a)?.first().copied(),
        None => None,
    };
    openecraft_core::ref_drawing::on_page(prj, page, key).map(Some)
}

fn file_name<'a>(a: &'a Args, default: &'a str) -> &'a str {
    a.str("file").filter(|f| !f.trim().is_empty()).unwrap_or(default)
}

/// The pictures of a type the arguments ask for.
fn picture_style(a: &Args, format: Format) -> Result<Style, String> {
    Style::new(format, a.int("width").unwrap_or(DEFAULT_WIDTH), output(a)?, a.int("depth"), a.int("quality"))
}

/// The export of one page as a picture.
fn picture(format: Format) -> impl Fn(&openecraft_core::model::Project, &openecraft_core::analysis::Analysis, &Args) -> Result<Export, String> + Send + Sync + 'static {
    move |prj, an, a| {
        let page = page_index(prj, a)?.ok_or_else(|| tr("This format needs a page").to_string())?;
        let style = picture_style(a, format)?;
        marked(prj, an, a, |prj, an| page_image::picture(prj, an, page, style).map(Export::Binary))
    }
}

/// The pages in a DXF file as the arguments `sheets` and `explode` say.
fn dxf(prj: &openecraft_core::model::Project, an: &openecraft_core::analysis::Analysis, pages: &[usize], a: &Args) -> Result<String, String> {
    let blocks = !a.flag("explode");
    if a.flag("sheets") { crate::dwg::sheets_dxf(prj, an, pages, blocks) } else { crate::dwg::pages_dxf_2004(prj, an, pages, blocks) }
}

/// The pages in a DWG file as the arguments `sheets` and `explode` say.
fn dwg(prj: &openecraft_core::model::Project, an: &openecraft_core::analysis::Analysis, pages: &[usize], a: &Args) -> Result<Vec<u8>, String> {
    let blocks = !a.flag("explode");
    if a.flag("sheets") { crate::dwg::sheets_dwg(prj, an, pages, blocks) } else { crate::dwg::pages_dwg_with(prj, an, pages, blocks) }
}

/// The paper of the options `paper` and `margin`.
fn on_paper(a: &Args) -> Result<Option<crate::pdf::OnPaper>, String> {
    let Some(name) = a.str("paper").filter(|n| !n.trim().is_empty()) else {
        return if a.num("margin").is_some() { Err(tr("The margin needs a paper format").into()) } else { Ok(None) };
    };
    let paper = Paper::ALL.into_iter().find(|p| p.size().is_some() && p.name().eq_ignore_ascii_case(name.trim())).ok_or_else(|| tr_fmt!("Unknown paper format {}", name))?;
    crate::pdf::OnPaper::new(paper, a.num("margin").unwrap_or(10.0)).map(Some)
}

/// The entries of this crate with the entry of the core list each follows.
const PLACES: &[(&str, &str)] = &[
    ("aml", "plc_plcnext"),
    ("kbl", "aml"),
    ("kbl_zip", "kbl"),
    ("harness_json", "kbl_zip"),
    ("harness_processing", "harness_json"),
    ("wire_komax", "harness_processing"),
    ("wire_schleuniger", "wire_komax"),
    ("wire_rittal", "wire_schleuniger"),
    ("png", "svg"),
    ("jpg", "png"),
    ("bmp", "jpg"),
    ("gif", "bmp"),
    ("tiff", "gif"),
    ("png_zip", "tiff"),
    ("svg_zip", "png_zip"),
    ("pdf", "html"),
    ("dxf", "pdf"),
    ("dxf_zip", "dxf"),
    ("dwg", "dxf_zip"),
    ("dwg_zip", "dwg"),
    ("vsdx", "dwg_zip"),
    ("lighting_report_pdf", "lighting_report"),
    ("lighting_ifc", "lighting_stf"),
    ("harness_gltf", "wire_rittal"),
    ("harness_jt", "harness_gltf"),
    ("harness_solidcraft", "harness_jt"),
    ("gltf", "marking_xlsx"),
    ("step", "gltf"),
    ("iges", "step"),
    ("ifc", "iges"),
    ("jt", "ifc"),
    ("parasolid", "jt"),
    ("solidcraft", "parasolid"),
    ("kicad_netlist", "solidcraft"),
    ("kicad_symbols", "kicad_netlist"),
    ("freecad", "kicad_symbols"),
];

fn entries() -> Vec<Exporter> {
    let mut reg = Registry::default();
    reg
    .exporter_with("aml", tr_const!("PLC hardware (AutomationML)"), "aml", false, vec![], text(|prj, an, _| Ok(openecraft_aml::aml::export(prj, &an.netlist))))
    .exporter_with("kbl", tr_const!("Harness (KBL, VDA 4964)"), "kbl", false, vec![HARNESS_OPT], text(|prj, an, a| openecraft_harness_formats::kbl::export(prj, an, a.str("harness"))))
    .exporter_with("kbl_zip", tr_const!("All harnesses as KBL files (ZIP)"), "zip", true, vec![], |prj, an, _| {
        with_harnesses(prj)?;
        Ok(Export::Binary(openecraft_harness_formats::kbl::zip(prj, an)))
    })
    .exporter_with("harness_json", tr_const!("Harness interface for machines and tools (JSON)"), "json", false, vec![HARNESSES], text(|prj, an, a| {
        with_harnesses(prj)?;
        openecraft_harness_formats::harness_export::document(prj, an, a.str("harness")).map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())
    }))
    .exporter_with("harness_processing", tr_const!("Wire processing list for cutting and crimping machines (CSV)"), "csv", false, vec![HARNESSES], text(|prj, an, a| {
        with_harnesses(prj)?;
        openecraft_harness_formats::harness_export::processing_list(prj, an, a.str("harness"))
    }))
    .exporter_with("wire_komax", tr_const!("Wire processing list for Komax machines (CSV)"), "csv", false, vec![HARNESSES], wire_machine(wire_machines::komax_charset, wire_machines::komax_in))
    .accepts(wire_machines::komax_charset())
    .exporter_with("wire_schleuniger", tr_const!("Wire processing list for Schleuniger machines (XML)"), "xml", false, vec![HARNESSES], wire_machine(wire_machines::schleuniger_charset, wire_machines::schleuniger_in))
    .accepts(wire_machines::schleuniger_charset())
    .exporter_with("wire_rittal", tr_const!("Wire processing list for Rittal Wire Terminal (CSV)"), "csv", false, vec![HARNESSES], wire_machine(wire_machines::rittal_charset, wire_machines::rittal_in))
    .accepts(wire_machines::rittal_charset())
    .exporter_with("png", tr_const!("PNG picture (one page)"), "png", true, vec![PAGE, WIDTH, DEPTH, OUTPUT, REVISION_STYLE, REVISION_SINCE], picture(Format::Png))
    .exporter_with("jpg", tr_const!("JPG picture (one page)"), "jpg", true, vec![PAGE, WIDTH, DEPTH, QUALITY, OUTPUT, REVISION_STYLE, REVISION_SINCE], picture(Format::Jpg))
    .exporter_with("bmp", tr_const!("BMP picture (one page)"), "bmp", true, vec![PAGE, WIDTH, DEPTH, OUTPUT, REVISION_STYLE, REVISION_SINCE], picture(Format::Bmp))
    .exporter_with("gif", tr_const!("GIF picture (one page)"), "gif", true, vec![PAGE, WIDTH, DEPTH, OUTPUT, REVISION_STYLE, REVISION_SINCE], picture(Format::Gif))
    .exporter_with("tiff", tr_const!("TIFF picture (one page)"), "tiff", true, vec![PAGE, WIDTH, DEPTH, OUTPUT, REVISION_STYLE, REVISION_SINCE], picture(Format::Tiff))
    .exporter_with("png_zip", tr_const!("Pages as pictures (ZIP)"), "zip", true, vec![PAGES, WORKING_SECTION, TYPE, WIDTH, DEPTH, QUALITY, OUTPUT, REVISION_STYLE, REVISION_SINCE], |prj, an, a| {
        let pages = selected_pages(prj, a)?;
        let key = a.str("type").filter(|t| !t.trim().is_empty()).unwrap_or(Format::Png.key());
        let format = Format::from_key(key).ok_or_else(|| tr_fmt!("Unknown picture type {}, use {}", key, Format::KEYS.join(", ")))?;
        let style = picture_style(a, format)?;
        marked(prj, an, a, |prj, an| page_image::pictures_zip(prj, an, &pages, style).map(Export::Binary))
    })
    .exporter_with("svg_zip", tr_const!("Pages as SVG images (ZIP)"), "zip", true, vec![PAGES, WORKING_SECTION, OUTPUT, REVISION_STYLE, REVISION_SINCE], |prj, an, a| {
        let (pages, mode) = (selected_pages(prj, a)?, output(a)?);
        marked(prj, an, a, |prj, an| page_files::zip(prj, &pages, "svg", false, |page| Ok(openecraft_core::svg::page_svg_mode(prj, an, page, mode).into_bytes())).map(Export::Binary))
    })
    .exporter_with("pdf", tr_const!("PDF document (bookmarks, linked cross references)"), "pdf", false, vec![PAGES, WORKING_SECTION, PDFA, LAYERS, PAPER, MARGIN, OUTPUT, REVISION_STYLE, REVISION_SINCE], text(|prj, an, a| {
        let options = crate::pdf::Options { pdfa: a.flag("pdfa"), layers: a.flag("layers"), output: output(a)?, paper: on_paper(a)? };
        let pages = selected_pages(prj, a)?;
        marked(prj, an, a, |prj, an| Ok(crate::pdf::document_pages_with(prj, an, &pages, options)))
    }))
    .exporter_with("dxf", tr_const!("DXF drawing"), "dxf", false, vec![PAGE_OPT, WORKING_SECTION, SHEETS, EXPLODE, REFERENCE, WITH_REFERENCE, REVISION_STYLE, REVISION_SINCE], text(|prj, an, a| {
        let (pages, blocks) = (pages(prj, a)?, !a.flag("explode"));
        let reference = in_reference(prj, a)?;
        marked(prj, an, a, |prj, an| {
            if let Some((page, id)) = reference {
                return crate::dwg::ascii_dxf(&crate::dwg::reference_drawing(prj, an, page, id, a.flag("with_reference"), blocks)?);
            }
            dxf(prj, an, &pages, a)
        })
    }))
    .exporter_with("dxf_zip", tr_const!("Pages as DXF drawings (ZIP)"), "zip", true, vec![PAGES, WORKING_SECTION, FOLDERS, SHEETS, EXPLODE, REVISION_STYLE, REVISION_SINCE], |prj, an, a| {
        let pages = selected_pages(prj, a)?;
        marked(prj, an, a, |prj, an| page_files::zip(prj, &pages, "dxf", a.flag("folders"), |page| dxf(prj, an, &[page], a).map(String::into_bytes)).map(Export::Binary))
    })
    .exporter_with("dwg", tr_const!("DWG drawing"), "dwg", true, vec![PAGE_OPT, WORKING_SECTION, SHEETS, EXPLODE, REFERENCE, WITH_REFERENCE, REVISION_STYLE, REVISION_SINCE], |prj, an, a| {
        let (pages, blocks) = (pages(prj, a)?, !a.flag("explode"));
        let reference = in_reference(prj, a)?;
        marked(prj, an, a, |prj, an| {
            if let Some((page, id)) = reference {
                return crate::dwg::reference_dwg(prj, an, page, id, a.flag("with_reference"), blocks).map(Export::Binary);
            }
            dwg(prj, an, &pages, a).map(Export::Binary)
        })
    })
    .exporter_with("dwg_zip", tr_const!("Pages as DWG drawings (ZIP)"), "zip", true, vec![PAGES, WORKING_SECTION, FOLDERS, SHEETS, EXPLODE, REVISION_STYLE, REVISION_SINCE], |prj, an, a| {
        let pages = selected_pages(prj, a)?;
        marked(prj, an, a, |prj, an| page_files::zip(prj, &pages, "dwg", a.flag("folders"), |page| dwg(prj, an, &[page], a)).map(Export::Binary))
    })
    .exporter_with("vsdx", tr_const!("Visio drawing (.vsdx)"), "vsdx", true, vec![PAGES, WORKING_SECTION, EXPLODE, OUTPUT, REVISION_STYLE, REVISION_SINCE], |prj, an, a| {
        let mode = output(a)?;
        let grouped = !a.flag("explode");
        let pages = selected_pages(prj, a)?;
        marked(prj, an, a, |prj, an| Ok(Export::Binary(crate::visio::export_pages_with(prj, an, &pages, mode, grouped))))
    })
    .exporter_with("lighting_report_pdf", tr_const!("Lighting report: a page per room with the map of its illuminance (PDF)"), "pdf", false, vec![ROOM], text(|prj, _, a| {
        let sheets = lighting_report::sheets_of(prj, a.str("room"))?;
        let draws: Vec<Sheet<'_>> = (0..sheets.len().max(1)).map(|k| -> Sheet<'_> { let sheets = &sheets; Box::new(move |d| lighting_report::draw_page(d, prj, sheets, k)) }).collect();
        let pages: Vec<openecraft_pdf::pdf::Drawing> = lighting_report::page_titles(prj, &sheets).into_iter().zip(&draws).map(|(title, draw)| openecraft_pdf::pdf::Drawing { title, size: lighting_report::SHEET, draw: draw.as_ref() }).collect();
        Ok(openecraft_pdf::pdf::drawings(&prj.info.name, &pages))
    }))
    .exporter_with("lighting_ifc", tr_const!("Rooms and luminaires for DIALux and Relux (IFC)"), "ifc", false, vec![FILE], text(|prj, _, a| Ok(crate::export3d::rooms_ifc(prj, file_name(a, "rooms.ifc")))))
    .exporter_with("harness_gltf", tr_const!("Harnesses in 3D (glTF)"), "gltf", false, vec![HARNESSES], text(|prj, an, a| {
        with_harnesses(prj)?;
        crate::export3d::harness_gltf(prj, an, a.str("harness"))
    }))
    .exporter_with("harness_jt", tr_const!("Harnesses in 3D (JT)"), "jt", true, vec![HARNESSES], |prj, an, a| {
        with_harnesses(prj)?;
        crate::export3d::harness_jt(prj, an, a.str("harness")).map(Export::Binary)
    })
    .exporter_with("harness_solidcraft", tr_const!("Harnesses in 3D (SolidCraft)"), "sc", true, vec![HARNESSES], |prj, an, a| {
        with_harnesses(prj)?;
        crate::export3d::harness_solidcraft(prj, an, a.str("harness")).map(Export::Binary)
    })
    .exporter_with("gltf", tr_const!("Panel layout in 3D (glTF)"), "gltf", false, vec![], text(|prj, _, _| {
        with_layout(prj)?;
        Ok(crate::export3d::gltf(prj))
    }))
    .exporter_with("step", tr_const!("Panel layout in 3D (STEP)"), "stp", false, vec![FILE], text(|prj, _, a| {
        with_layout(prj)?;
        Ok(crate::export3d::step(prj, file_name(a, "panel.stp")))
    }))
    .exporter_with("iges", tr_const!("Panel layout in 3D (IGES)"), "igs", false, vec![FILE], text(|prj, _, a| {
        with_layout(prj)?;
        Ok(crate::export3d::iges(prj, file_name(a, "panel.igs")))
    }))
    .exporter_with("ifc", tr_const!("Panel layout in 3D (IFC)"), "ifc", false, vec![FILE], text(|prj, _, a| {
        with_layout(prj)?;
        Ok(crate::export3d::ifc(prj, file_name(a, "panel.ifc")))
    }))
    .exporter_with("jt", tr_const!("Panel layout in 3D (JT)"), "jt", true, vec![], |prj, _, _| {
        with_layout(prj)?;
        Ok(Export::Binary(crate::export3d::jt(prj)))
    })
    .exporter_with("parasolid", tr_const!("Panel layout in 3D (Parasolid XT)"), "x_t", false, vec![], text(|prj, _, _| {
        with_layout(prj)?;
        Ok(crate::export3d::parasolid(prj))
    }))
    .exporter_with("solidcraft", tr_const!("Panel layout in 3D (SolidCraft)"), "sc", true, vec![], |prj, _, _| {
        with_layout(prj)?;
        Ok(Export::Binary(crate::export3d::solidcraft(prj)))
    })
    .exporter_with("kicad_netlist", tr_const!("KiCad netlist of the devices and potentials (.net)"), "net", false, vec![], text(|prj, an, _| Ok(openecraft_kicad::kicad::net::export(prj, an))))
    .exporter_with("kicad_symbols", tr_const!("KiCad symbol library (.kicad_sym)"), "kicad_sym", false, vec![ALL_SYMBOLS], text(|prj, _, a| Ok(openecraft_kicad::kicad::sym::export_project(prj, a.flag("all")))))
    .exporter_with("freecad", tr_const!("Panel layout in 3D for FreeCAD (macro)"), "FCMacro", false, vec![], text(|prj, _, _| {
        with_layout(prj)?;
        Ok(openecraft_freecad::freecad::macro_text(prj))
    }));
    reg.exporters
}

/// The built-in exports in the order of File › Export.
pub fn builtin() -> Vec<Exporter> {
    let mut all = openecraft_core::exporters::builtin();
    for (entry, (name, after)) in entries().into_iter().zip(PLACES) {
        debug_assert_eq!(&entry.name, name);
        let at = all.iter().position(|e| e.name == *after).expect("the entry it follows") + 1;
        all.insert(at, entry);
    }
    all
}

#[cfg(test)]
mod tests;
