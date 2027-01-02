//! The built-in exports that need this crate (PDF, DXF and DWG and the exchange files of the panel layout
//! and the harnesses in 3D, SolidCraft among them) as registry entries ([`Exporter`]). [`builtin`] is the whole list of
//! `openecraft_core::exporters::builtin` with them at their places in File › Export.

use openecraft_core::dxf::DxfStyle;
use crate::page_files;
use crate::page_image::{self, Format, Style, DEFAULT_WIDTH, QUALITIES, WIDTHS};
use openecraft_core::analysis::Analysis;
use openecraft_core::translation::{language_name, with_language};
use openecraft_core::exporters::{languages, marked, output, page_index, pages, selected_pages, text, with_harnesses, with_layout, HARNESSES, LANGUAGES, OUTPUT, PAGE, PAGES, PAGE_OPT, REVISION_SINCE, REVISION_STYLE, ROOM, WORKING_SECTION};
use openecraft_core::charset::{to_windows_1252, Changed, Charset};
use openecraft_core::collected_files;
use openecraft_core::model::Project;
use openecraft_core::frame::Paper;
use openecraft_core::ext::{Export, Exported, Exporter, Registry};
use openecraft_core::params::{optional, optional_values, Args, Kind, Param};
use openecraft_core::render::{device_pages, lighting_report, Draw};
use openecraft_harness_formats::harness_export::{processing_text_by, Source};
use openecraft_harness_formats::wire_machines::{self, Texts};
use openecraft_harness_formats::wire_record::{self, Wires};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_pdf::linear::fast_web_view;
use openecraft_pdf::protect::{protect, protect_for_web, Protection};

const FILE: Param = optional("file", Kind::Str, tr_const!("File name written into the file header"));
const PDFA: Param = optional("pdfa", Kind::Bool, tr_const!("PDF/A-3b for archiving (fonts embedded, XMP metadata, sRGB output intent)"));
const SHEETS: Param = optional("sheets", Kind::Bool, tr_const!("A paper space layout per page (AutoCAD 2004) instead of the pages side by side in model space"));
const EXPLODE: Param = optional("explode", Kind::Bool, tr_const!("Symbols as single lines and texts instead of blocks with their device tags and connection points as attributes"));
const FILE_NAME: Param = optional("file_name", Kind::Str, tr_const!("Name of every file with the placeholders of title blocks, / between folders, e.g. {page.function}/{page.name} {page.description}; {prop:…} for any property of the page or the project (default: the full page name)"));
const FOLDERS: Param = optional("folders", Kind::Bool, tr_const!("A folder per structure identifier of the page tree, e.g. =A1 with +CAB1 in it"));
pub const WIRES: Param = optional_values("source", tr_const!("Wires in the list: harness, panel (single wires of the panel layout) or all (default: harness, panel in a project without harnesses)"), &["harness", "panel", "all"]);
pub const WIRES_IN: Param = optional("enclosure", Kind::Str, tr_const!("Enclosure whose single wires are listed, e.g. +CAB1 (default: all)"));
const SCOPE: Param = optional_values("scope", tr_const!("Which wires: all (default) or new, those no machine got yet or got otherwise (mark_wires_exported)"), &["all", "new"]);
const NAMED: Param = optional("wires", Kind::Str, tr_const!("Only these wires, separated by semicolons, each by its two ends (-S1:13|-K1:A1), its number or its ID; between the same ends a number behind them names one wire (-S1:13|-K1:A1|12), #2 the second (default: all wires of the source)"));
const SEPARATOR: Param = optional_values("separator", tr_const!("Separator of the fields: semicolon (default), comma or tab"), &["semicolon", "comma", "tab"]);
const ENCODING: Param = optional_values("encoding", tr_const!("Character set of the list: utf-8 (default), utf-8-bom (with byte order mark) or windows-1252; a character it lacks is an error"), &["utf-8", "utf-8-bom", "windows-1252"]);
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
const ZOOM: Param = optional("zoom", Kind::Str, tr_const!("What a link to a place on a page shows: keep (the zoom of the viewer, the default), page (the whole page) or a percentage of the size of the drawing, e.g. 200"));
const BOOKMARKS: Param = optional_values("bookmarks", tr_const!("Bookmarks by the page tree (structure, the default) or in a group per page type (page_type)"), &crate::pdf::Bookmarks::NAMES);
const BOOKMARK_TEXT: Param = optional("bookmark_text", Kind::Str, tr_const!("Text of the bookmark of every page with the placeholders of title blocks, e.g. {sheet} {page.description}; {prop:…} for any property of the page or the project (default: the full page name and the description)"));
const DEVICES: Param = optional("device_pages", Kind::Bool, tr_const!("A page for every device on the exported pages, after them: its properties, its parts and a link to every place it is drawn at"));
const DEVICE_FILTER: Param = optional("device_filter", Kind::Str, tr_const!("Only the devices whose tag matches, with device_pages: * and ? as placeholders, several separated by commas, e.g. *-K*, =A1* (default: all)"));
const DEVICE_AREAS: Param = optional("device_areas", Kind::Str, tr_const!("Sections of the pages of the devices in their order, separated by commas: properties, parts, placements (default: all)"));
const DEVICE_PROPERTIES: Param = optional("device_properties", Kind::Str, tr_const!("Properties of a device on its page in their order, separated by ;, by name or property key, each with a name of its own after =, e.g. device.description=Purpose (default: those set at the device)"));
const PART_PROPERTIES: Param = optional("part_properties", Kind::Str, tr_const!("Properties of every part on the page of a device (as device_properties), e.g. part.manufacturer; part.price (default: the technical data, without prices and suppliers)"));
const JUMP_CHAIN: Param = optional("jump_chain", Kind::Bool, tr_const!("Three links on every symbol: left to the next place of its device, right to the one before, in the middle to the main function, from there to the page of the device (with device_pages)"));
const SKIP_MISSING: Param = optional("skip_missing", Kind::Bool, tr_const!("Also when linked files are not collected in the project: they are left out (default: the export is refused)"));
const READ_ONLY: Param = optional("read_only", Kind::Bool, tr_const!("The PDF can be read, printed and copied but not changed or commented; readers keep this rule, it is no lock (not with pdfa)"));
const PASSWORD: Param = optional("password", Kind::Str, tr_const!("Password a reader asks for before it opens the PDF, in letters, digits and signs of the English keyboard; the file is encrypted with AES-256 (not with pdfa)"));
const FAST_WEB_VIEW: Param = optional("fast_web_view", Kind::Bool, tr_const!("Fast web view: a viewer shows the pages of a PDF on a web server without loading the whole file first"));
const LAYERS: Param = optional("layers", Kind::Bool, tr_const!("Layers a viewer can switch (one per drawing layer or kind of line)"));
const TEXT_FROM: Param = optional("text_from", Kind::Str, tr_const!("Text the machine prints at the start of every wire, e.g. {wire} {to}; {wire}, {from}, {to}, {harness}, {color} and {section} stand for the values of the wire"));
const TEXT_TO: Param = optional("text_to", Kind::Str, tr_const!("Text the machine prints at the end of every wire (as text_from)"));
const TEXT_MIDDLE: Param = optional("text_middle", Kind::Str, tr_const!("Text the machine prints between the ends of every wire (as text_from)"));

/// What writes a wire machine list with the names and markings in the characters given.
type WireMachine = fn(&openecraft_core::model::Project, &openecraft_core::analysis::Analysis, Wires, Option<&Charset>, Texts) -> Result<(String, Vec<Changed>), String>;

/// The names of the files of an export with a file per page.
fn naming<'a>(a: &'a Args) -> page_files::Naming<'a> {
    page_files::Naming { folders: a.flag("folders"), pattern: a.str("file_name").unwrap_or_default().trim() }
}

/// The document `pdf` makes, protected and in the order the arguments `read_only`, `password` and `fast_web_view` say.
fn finished(a: &Args, pdf: impl FnOnce() -> Result<String, String>) -> Result<Export, String> {
    let protection = Protection { read_only: a.flag("read_only"), password: a.str("password").unwrap_or_default() };
    let web = a.flag("fast_web_view");
    if protection.is_none() {
        let pdf = pdf()?;
        return if web { fast_web_view(&pdf).map(Export::Binary) } else { Ok(Export::Text(pdf)) };
    }
    if a.flag("pdfa") {
        return Err(tr("A PDF/A document takes neither a password nor read-only output").into());
    }
    protection.check()?;
    let write = if web { protect_for_web } else { protect };
    write(&pdf()?, protection).map(Export::Binary)
}

/// The PDF document of the arguments `a`, with links to the collected files `documents` beside it.
fn pdf_document(prj: &Project, an: &Analysis, a: &Args, documents: &[(String, String)]) -> Result<String, String> {
    let text = |name: &str| a.str(name).unwrap_or_default().trim();
    let devices = if a.flag("device_pages") { Some(device_pages::Choice::new(prj, text("device_filter"), text("device_areas"), text("device_properties"), text("part_properties"))?) } else { None };
    let options = crate::pdf::Options { pdfa: a.flag("pdfa"), layers: a.flag("layers"), output: output(a)?, paper: on_paper(a)?, zoom: crate::pdf::LinkZoom::parse(a.str("zoom").unwrap_or_default())?, bookmarks: crate::pdf::Bookmarks::parse(a.str("bookmarks").unwrap_or_default())?, bookmark_text: a.str("bookmark_text").unwrap_or_default().trim(), devices: devices.as_ref(), jump_chain: a.flag("jump_chain"), documents };
    let (pages, languages) = (selected_pages(prj, a)?, languages(prj, a)?);
    if let Some(name) = page_files::unknown_placeholder(prj, options.bookmark_text) {
        return Err(tr_fmt!("Unknown placeholder {} in the text of the bookmarks", name));
    }
    if let Some(filter) = options.devices.map(|c| c.filter.as_str()).filter(|f| !f.is_empty() && device_pages::devices(an, &pages, f).next().is_none()) {
        return Err(tr_fmt!("No device on the exported pages matches {}", filter));
    }
    if languages.is_empty() {
        return marked(prj, an, a, |prj, an| Ok(crate::pdf::document_pages_with(prj, an, &pages, options)));
    }
    let parts: Result<Vec<_>, String> = languages.iter().map(|lang| {
        with_language(prj, lang, |prj| {
            let mut translated = Analysis::build(prj);
            translated.set_reports(an.reports().iter().cloned());
            marked(prj, &translated, a, |prj, an| Ok(crate::pdf::part(prj, an, &pages, options, language_name(lang))))
        })
    }).collect();
    Ok(crate::pdf::document_of_parts(prj, parts?, options))
}

/// A wire machine list with the names and markings in the characters of the argument `charset`
/// (an export profile), else as the project has them; and those that changed.
fn wire_machine(accepts: fn() -> Charset, f: WireMachine) -> impl Fn(&openecraft_core::model::Project, &openecraft_core::analysis::Analysis, &Args) -> Result<Exported, String> + Send + Sync + 'static {
    move |prj, an, a| {
        let wires = wires_of(prj, a)?;
        let charset = a.value(openecraft_core::interchange::CHARSET).map(|_| openecraft_core::interchange::charset_of(a, accepts()));
        let printed = |name: &str| a.str(name).unwrap_or_default().trim();
        let texts = Texts::new(printed("text_from"), printed("text_to"), printed("text_middle"))?;
        let (text, changed) = f(prj, an, wires, charset.as_ref(), texts)?;
        Ok(Exported { content: Export::Text(text), changed, left_out: Vec::new() })
    }
}

/// The wires a list for wire machines holds: those of [`source_of`], and of them as `scope` says.
fn wires_of<'a>(prj: &openecraft_core::model::Project, a: &'a Args) -> Result<Wires<'a>, String> {
    let open = match a.str("scope").map(str::trim).filter(|t| !t.is_empty()) {
        None | Some("all") => false,
        Some("new") => true,
        Some(other) => return Err(tr_fmt!("Unknown scope {}, use all or new", other)),
    };
    let named = a.str("wires").filter(|n| n.split(';').any(|n| !n.trim().is_empty()));
    let source = match named {
        // A wire named is looked for everywhere, unless the list is told whose wires it holds.
        Some(_) if ["source", "harness", "enclosure"].iter().all(|n| a.str(n).is_none_or(|t| t.trim().is_empty())) => Source::All,
        _ => source_of(prj, a)?,
    };
    Ok(Wires { source, open, named })
}

/// The general wire processing list with the separator and in the character set of the arguments.
fn processing(prj: &openecraft_core::model::Project, an: &openecraft_core::analysis::Analysis, a: &Args) -> Result<Export, String> {
    let given = |name: &str| a.str(name).map(|t| t.trim().to_ascii_lowercase()).unwrap_or_default();
    let separator = match given("separator").as_str() {
        "" | "semicolon" => ';',
        "comma" => ',',
        "tab" => '\t',
        other => return Err(tr_fmt!("Unknown separator {}, use semicolon, comma or tab", other)),
    };
    let rows = wire_record::rows(prj, an, wires_of(prj, a)?)?;
    let text = processing_text_by(&rows, separator);
    match given("encoding").as_str() {
        "" | "utf-8" => Ok(Export::Text(text)),
        "utf-8-bom" => Ok(Export::Text(format!("\u{feff}{text}"))),
        "windows-1252" => to_windows_1252(&text).map(Export::Binary).map_err(|c| {
            let field = rows.iter().flatten().find(|f| f.contains(c)).map_or("", String::as_str);
            tr_fmt!("Windows-1252 has no character {} ({}): save the list in UTF-8 or change the text", c, field)
        }),
        other => Err(tr_fmt!("Unknown character set {}, use utf-8, utf-8-bom or windows-1252", other)),
    }
}

/// Whose wires a list for wire machines holds: as `source` says; without it those of the harness or
/// the enclosure named, else of the harnesses, and of the panel layout in a project without any.
pub fn source_of<'a>(prj: &openecraft_core::model::Project, a: &'a Args) -> Result<Source<'a>, String> {
    let given = |name: &str| a.str(name).map(str::trim).filter(|t| !t.is_empty());
    let (harness, enclosure) = (given("harness"), given("enclosure"));
    let source = match given("source") {
        Some(s) => s,
        None if harness.is_some() => "harness",
        None if enclosure.is_some() || prj.harnesses.is_empty() => "panel",
        None => "harness",
    };
    if (harness.is_some() && source != "harness") || (enclosure.is_some() && source != "panel") {
        return Err(tr("A harness goes with the source harness, an enclosure with the source panel").into());
    }
    match source {
        "harness" => with_harnesses(prj).map(|()| Source::Harness(harness)),
        "panel" => match enclosure {
            Some(name) => prj.layout.enclosures.iter().position(|e| e.name == name).map(|e| Source::Panel(Some(e))).ok_or_else(|| tr_fmt!("No enclosure named {}", name)),
            None => Ok(Source::Panel(None)),
        },
        "all" => Ok(Source::All),
        other => Err(tr_fmt!("Unknown source {}, use panel, harness or all", other)),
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

/// The options of an export or a tool that writes a DXF file ([`dxf_style`]).
pub const INDEX_COLORS: Param = optional("index_colors", Kind::Bool, tr_const!("DXF: the nearest colour of the colour index instead of true colours"));
pub const NO_LINE_WEIGHTS: Param = optional("no_line_weights", Kind::Bool, tr_const!("DXF: without line weights"));
pub const UTF8: Param = optional("utf8", Kind::Bool, tr_const!("DXF: texts in UTF-8 (AutoCAD 2007) instead of character codes"));

/// The style the arguments ask for.
pub fn dxf_style(a: &Args) -> DxfStyle {
    DxfStyle { index_colors: a.flag("index_colors"), no_line_weights: a.flag("no_line_weights"), utf8: a.flag("utf8") }
}

fn with_dxf_style(mut params: Vec<Param>) -> Vec<Param> {
    params.extend([INDEX_COLORS, NO_LINE_WEIGHTS, UTF8]);
    params
}

/// The pages in a DXF file as the arguments `sheets` and `explode` say.
fn dxf(prj: &openecraft_core::model::Project, an: &openecraft_core::analysis::Analysis, pages: &[usize], a: &Args) -> Result<String, String> {
    let blocks = !a.flag("explode");
    if a.flag("sheets") { crate::dwg::sheets_dxf(prj, an, pages, blocks, dxf_style(a)) } else { crate::dwg::pages_dxf_2004(prj, an, pages, blocks, dxf_style(a)) }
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
    ("wire_removals", "wire_rittal"),
    ("png", "svg"),
    ("jpg", "png"),
    ("bmp", "jpg"),
    ("gif", "bmp"),
    ("tiff", "gif"),
    ("png_zip", "tiff"),
    ("svg_zip", "png_zip"),
    ("pdf", "html"),
    ("pdf_zip", "pdf"),
    ("pdf_documents", "pdf_zip"),
    ("dxf", "pdf_documents"),
    ("dxf_zip", "dxf"),
    ("dwg", "dxf_zip"),
    ("dwg_zip", "dwg"),
    ("vsdx", "dwg_zip"),
    ("lighting_report_pdf", "lighting_report"),
    ("lighting_ifc", "lighting_stf"),
    ("harness_gltf", "wire_removals"),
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
    .exporter_with("harness_processing", tr_const!("Wire processing list for cutting and crimping machines (CSV)"), "csv", false, vec![WIRES, HARNESSES, WIRES_IN, SCOPE, NAMED, SEPARATOR, ENCODING], processing)
    .exporter_with("wire_komax", tr_const!("Wire processing list for Komax machines (CSV)"), "csv", false, vec![WIRES, HARNESSES, WIRES_IN, SCOPE, NAMED, TEXT_FROM, TEXT_TO, TEXT_MIDDLE], wire_machine(wire_machines::komax_charset, wire_machines::komax_in))
    .accepts(wire_machines::komax_charset())
    .exporter_with("wire_schleuniger", tr_const!("Wire processing list for Schleuniger machines (XML)"), "xml", false, vec![WIRES, HARNESSES, WIRES_IN, SCOPE, NAMED, TEXT_FROM, TEXT_TO, TEXT_MIDDLE], wire_machine(wire_machines::schleuniger_charset, wire_machines::schleuniger_in))
    .accepts(wire_machines::schleuniger_charset())
    .exporter_with("wire_rittal", tr_const!("Wire processing list for Rittal Wire Terminal (CSV)"), "csv", false, vec![WIRES, HARNESSES, WIRES_IN, SCOPE, NAMED, TEXT_FROM, TEXT_TO, TEXT_MIDDLE], wire_machine(wire_machines::rittal_charset, wire_machines::rittal_in))
    .accepts(wire_machines::rittal_charset())
    .exporter_with("wire_removals", tr_const!("Exported wires that were deleted or changed (CSV)"), "csv", false, vec![], text(|prj, an, _| wire_record::removal_list(prj, an)))
    .exporter_with("png", tr_const!("PNG picture (one page)"), "png", true, vec![PAGE, WIDTH, DEPTH, OUTPUT, REVISION_STYLE, REVISION_SINCE], picture(Format::Png))
    .exporter_with("jpg", tr_const!("JPG picture (one page)"), "jpg", true, vec![PAGE, WIDTH, DEPTH, QUALITY, OUTPUT, REVISION_STYLE, REVISION_SINCE], picture(Format::Jpg))
    .exporter_with("bmp", tr_const!("BMP picture (one page)"), "bmp", true, vec![PAGE, WIDTH, DEPTH, OUTPUT, REVISION_STYLE, REVISION_SINCE], picture(Format::Bmp))
    .exporter_with("gif", tr_const!("GIF picture (one page)"), "gif", true, vec![PAGE, WIDTH, DEPTH, OUTPUT, REVISION_STYLE, REVISION_SINCE], picture(Format::Gif))
    .exporter_with("tiff", tr_const!("TIFF picture (one page)"), "tiff", true, vec![PAGE, WIDTH, DEPTH, OUTPUT, REVISION_STYLE, REVISION_SINCE], picture(Format::Tiff))
    .exporter_with("png_zip", tr_const!("Pages as pictures (ZIP)"), "zip", true, vec![PAGES, WORKING_SECTION, FOLDERS, FILE_NAME, TYPE, WIDTH, DEPTH, QUALITY, OUTPUT, REVISION_STYLE, REVISION_SINCE], |prj, an, a| {
        let pages = selected_pages(prj, a)?;
        let key = a.str("type").filter(|t| !t.trim().is_empty()).unwrap_or(Format::Png.key());
        let format = Format::from_key(key).ok_or_else(|| tr_fmt!("Unknown picture type {}, use {}", key, Format::KEYS.join(", ")))?;
        let style = picture_style(a, format)?;
        marked(prj, an, a, |prj, an| page_image::pictures_zip(prj, an, &pages, style, naming(a)).map(Export::Binary))
    })
    .exporter_with("svg_zip", tr_const!("Pages as SVG images (ZIP)"), "zip", true, vec![PAGES, WORKING_SECTION, FOLDERS, FILE_NAME, OUTPUT, REVISION_STYLE, REVISION_SINCE], |prj, an, a| {
        let (pages, mode) = (selected_pages(prj, a)?, output(a)?);
        marked(prj, an, a, |prj, an| page_files::zip(prj, &pages, "svg", naming(a), |page| Ok(openecraft_core::svg::page_svg_mode(prj, an, page, mode).into_bytes())).map(Export::Binary))
    })
    .exporter_with("pdf", tr_const!("PDF document (bookmarks, linked cross references)"), "pdf", false, vec![PAGES, WORKING_SECTION, PDFA, LAYERS, PAPER, MARGIN, OUTPUT, ZOOM, BOOKMARKS, BOOKMARK_TEXT, DEVICES, DEVICE_FILTER, DEVICE_AREAS, DEVICE_PROPERTIES, PART_PROPERTIES, JUMP_CHAIN, LANGUAGES, READ_ONLY, PASSWORD, FAST_WEB_VIEW, REVISION_STYLE, REVISION_SINCE], |prj, an, a| finished(a, || pdf_document(prj, an, a, &[])))
    .own_languages()
    .exporter_with("pdf_zip", tr_const!("Pages as PDF documents (ZIP)"), "zip", true, vec![PAGES, WORKING_SECTION, FOLDERS, FILE_NAME, PDFA, LAYERS, PAPER, MARGIN, OUTPUT, READ_ONLY, PASSWORD, REVISION_STYLE, REVISION_SINCE], |prj, an, a| {
        let options = crate::pdf::Options { pdfa: a.flag("pdfa"), layers: a.flag("layers"), output: output(a)?, paper: on_paper(a)?, ..Default::default() };
        let pages = selected_pages(prj, a)?;
        marked(prj, an, a, |prj, an| page_files::zip(prj, &pages, "pdf", naming(a), |page| finished(a, || Ok(crate::pdf::document_pages_with(prj, an, &[page], options))).map(Export::into_bytes)).map(Export::Binary))
    })
    .exporter_with("pdf_documents", tr_const!("PDF document with its linked documents (ZIP)"), "zip", true, vec![PAGES, WORKING_SECTION, PDFA, LAYERS, PAPER, MARGIN, OUTPUT, ZOOM, BOOKMARKS, BOOKMARK_TEXT, DEVICES, DEVICE_FILTER, DEVICE_AREAS, DEVICE_PROPERTIES, PART_PROPERTIES, JUMP_CHAIN, LANGUAGES, READ_ONLY, PASSWORD, FAST_WEB_VIEW, REVISION_STYLE, REVISION_SINCE, SKIP_MISSING], |prj, an, a| {
        let documents = page_files::documents(prj);
        let missing = collected_files::missing(prj);
        if !missing.is_empty() && !a.flag("skip_missing") {
            return Err(tr_fmt!("Linked files that are not collected in the project: {}. Collect them first or export without them (skip_missing)", missing.join(", ")));
        }
        let pdf = finished(a, || pdf_document(prj, an, a, &documents))?.into_bytes();
        let mut left_out: Vec<String> = missing.iter().map(|link| tr_fmt!("The export lacks the linked file {}: it is not collected in the project", link)).collect();
        if documents.is_empty() && missing.is_empty() {
            left_out.push(tr("The project has no linked files collected in it").into());
        }
        Ok(Exported { content: Export::Binary(page_files::with_documents(prj, &pdf, &documents)?), changed: Vec::new(), left_out })
    })
    .own_languages()
    .exporter_with("dxf", tr_const!("DXF drawing"), "dxf", false, with_dxf_style(vec![PAGE_OPT, WORKING_SECTION, SHEETS, EXPLODE, REFERENCE, WITH_REFERENCE, REVISION_STYLE, REVISION_SINCE]), text(|prj, an, a| {
        let (pages, blocks) = (pages(prj, a)?, !a.flag("explode"));
        let reference = in_reference(prj, a)?;
        marked(prj, an, a, |prj, an| {
            if let Some((page, id)) = reference {
                return crate::dwg::dxf_in(crate::dwg::reference_drawing(prj, an, page, id, a.flag("with_reference"), blocks)?, dxf_style(a));
            }
            dxf(prj, an, &pages, a)
        })
    }))
    .exporter_with("dxf_zip", tr_const!("Pages as DXF drawings (ZIP)"), "zip", true, with_dxf_style(vec![PAGES, WORKING_SECTION, FOLDERS, FILE_NAME, SHEETS, EXPLODE, REVISION_STYLE, REVISION_SINCE]), |prj, an, a| {
        let pages = selected_pages(prj, a)?;
        marked(prj, an, a, |prj, an| page_files::zip(prj, &pages, "dxf", naming(a), |page| dxf(prj, an, &[page], a).map(String::into_bytes)).map(Export::Binary))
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
    .exporter_with("dwg_zip", tr_const!("Pages as DWG drawings (ZIP)"), "zip", true, vec![PAGES, WORKING_SECTION, FOLDERS, FILE_NAME, SHEETS, EXPLODE, REVISION_STYLE, REVISION_SINCE], |prj, an, a| {
        let pages = selected_pages(prj, a)?;
        marked(prj, an, a, |prj, an| page_files::zip(prj, &pages, "dwg", naming(a), |page| dwg(prj, an, &[page], a)).map(Export::Binary))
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
