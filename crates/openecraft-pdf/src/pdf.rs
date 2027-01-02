//! PDF export of all pages (each in the paper format of its plot frame): vector
//! graphics, Helvetica text, clickable cross references and report rows, one bookmark
//! per page; the files of document pages are attached to their page. Texts with
//! characters beyond WinAnsi (Polish, Czech, Turkish, Greek, Cyrillic …) use a subset
//! of the bundled Ubuntu font, embedded with a ToUnicode map so they can be searched
//! and copied; characters it lacks come from a system fallback font or the bundled
//! Chinese, Japanese and Korean fonts. The file is plain ASCII (non-ASCII text is written as WinAnsi octal
//! escapes, images, attachments and the font ASCII85 encoded); an image shown on several
//! pages is written once.
//!
//! [`Options`] add what archives and viewers ask for. *PDF/A-3b* (ISO 19005-3, chosen
//! over 2b because the files of document pages are attached, which only part 3 allows)
//! embeds every font, writes the XMP metadata, an sRGB output intent (`srgb`) and the
//! identifiers the standard wants. *Layers* put the drawing into optional content
//! groups a viewer can switch: one per layer of the drawing, otherwise one per kind of
//! line (wires, texts, frame, cross references …). A *paper* format scales every page to
//! it ([`Fit`]); the page keeps the scale, so that comments made on it are read back at
//! their place in the drawing (`pdf_comments`).

use openecraft_core::frame::Paper;
use openecraft_core::geom::{p, P};
use openecraft_core::model::{PageKind, Project};
use openecraft_core::plotstyle::{OutputMode, PlotDraw};
use openecraft_core::render::{draw_page, Draw, Ink, Opts, TextStyle, VAnchor};
use openecraft_core::render::device_pages;
use openecraft_core::analysis::Analysis;
use openecraft_core::symbols::Anchor;
use openecraft_core::ttf::Font;
use openecraft_fonts::Fallback;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::OnceLock;

/// The font size (PDF units) that draws the capitals of `font` (none: Helvetica, Courier for
/// `mono`) as high as the size of the text, like every other output.
fn font_size(st: &TextStyle, font: Option<&Font<'_>>, mono: bool) -> f32 {
    use openecraft_core::text_height::{em, COURIER_CAP, HELVETICA_CAP};
    let cap = match font {
        Some(f) if f.cap_height > 0 => f.cap_height as f32 / f.units_per_em as f32,
        _ if mono => COURIER_CAP,
        _ => HELVETICA_CAP,
    };
    em(st.size, cap) * K
}

/// The embedded font for texts beyond WinAnsi.
fn unicode_font() -> Option<&'static Font<'static>> {
    static FONT: OnceLock<Option<Font<'static>>> = OnceLock::new();
    FONT.get_or_init(|| Font::parse(epaint_default_fonts::UBUNTU_LIGHT)).as_ref()
}

static FALLBACK: OnceLock<Option<Font<'static>>> = OnceLock::new();

/// Sets a second embedded font (F6) for characters the bundled font lacks, e.g. a
/// system font with Chinese, Japanese or Korean glyphs (`.ttf` or the first font of a
/// `.ttc`). Only fonts with TrueType outlines are taken; it can be set once. Returns
/// whether the font is used.
pub fn set_fallback_font(data: Vec<u8>) -> bool {
    let data: &'static [u8] = Box::leak(data.into_boxed_slice());
    let font = Font::parse_collection(data, 0).filter(|f| f.has_outlines());
    let ok = font.is_some();
    ok && FALLBACK.set(font).is_ok()
}

fn fallback_font() -> Option<&'static Font<'static>> {
    FALLBACK.get().and_then(|f| f.as_ref())
}

/// Number of the system fallback font (`/F6`); the bundled CJK fonts follow (F7 …).
const FALLBACK_SLOT: u8 = 6;

/// The bundled Chinese, Japanese and Korean fonts (F7, F8, F9).
fn cjk_fonts() -> &'static [Option<Font<'static>>] {
    static FONTS: OnceLock<Vec<Option<Font<'static>>>> = OnceLock::new();
    FONTS.get_or_init(|| openecraft_fonts::CJK.iter().map(|f| Font::parse(f.data)).collect())
}

/// The fonts for characters the bundled Ubuntu font lacks with their numbers, in the
/// order they are tried (`openecraft_fonts::fallback_order`, as on screen).
fn fallbacks() -> Vec<(u8, &'static Font<'static>)> {
    let system = fallback_font().map(|f| (FALLBACK_SLOT, f));
    openecraft_fonts::fallback_order(openecraft_i18n::lang().code(), system)
        .into_iter()
        .filter_map(|f| match f {
            Fallback::System(s) => Some(s),
            Fallback::Bundled(b) => {
                let i = openecraft_fonts::CJK.iter().position(|c| c == b)?;
                Some((FALLBACK_SLOT + 1 + i as u8, cjk_fonts()[i].as_ref()?))
            }
        })
        .collect()
}

/// The font a character of a Unicode text is written with: the bundled one (5), or the
/// first fallback that has the glyph.
fn font_of(primary: &'static Font<'static>, c: char, fallbacks: &[(u8, &'static Font<'static>)]) -> (u8, &'static Font<'static>) {
    if primary.glyph(c) != 0 {
        return (5, primary);
    }
    fallbacks.iter().find(|(_, f)| f.glyph(c) != 0).copied().unwrap_or((5, primary))
}

/// Width of a character in the font it is written with ([`font_of`]), in em.
fn advance(primary: &'static Font<'static>, c: char, fallbacks: &[(u8, &'static Font<'static>)]) -> f32 {
    let (_, font) = font_of(primary, c, fallbacks);
    font.advance(font.glyph(c)) as f32 / font.units_per_em as f32
}

/// The text has characters Helvetica (WinAnsi) cannot show.
fn needs_unicode(text: &str) -> bool {
    text.chars().any(|c| c != '?' && win_ansi(c) == b'?')
}

/// ASCII85 encoding (PDF filter `ASCII85Decode`), with the end marker.
pub(crate) fn ascii85(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len() * 5 / 4 + 4);
    for chunk in data.chunks(4) {
        let mut b = [0u8; 4];
        b[..chunk.len()].copy_from_slice(chunk);
        let v = u32::from_be_bytes(b);
        if v == 0 && chunk.len() == 4 {
            out.push('z');
            continue;
        }
        let mut digits = [0u8; 5];
        let mut n = v;
        for d in digits.iter_mut().rev() {
            *d = (n % 85) as u8 + b'!';
            n /= 85;
        }
        for d in &digits[..chunk.len() + 1] {
            out.push(*d as char);
        }
    }
    out.push_str("~>");
    out
}

mod srgb;

/// What the file is to be besides a drawing.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options<'a> {
    /// PDF/A-3b: embedded fonts, XMP metadata, sRGB output intent.
    pub pdfa: bool,
    /// Optional content groups (layers) a viewer can switch.
    pub layers: bool,
    /// Colour, grey or black and white (the plot style table of the project applies).
    pub output: OutputMode,
    /// The paper every page is scaled to; none: each in the format of its plot frame.
    pub paper: Option<OnPaper>,
    /// What a viewer shows of a page a link to a place on it opens.
    pub zoom: LinkZoom,
    pub bookmarks: Bookmarks,
    /// The text of the bookmark of a page, with the placeholders of title blocks; empty: its full name and description.
    pub bookmark_text: &'a str,
    /// A page per device after the pages of the project ([`device_pages`]) for those and with the data chosen; none: no such pages.
    pub devices: Option<&'a device_pages::Choice>,
    /// Every symbol leads to the other places of its device too ([`device_pages::links`]).
    pub jump_chain: bool,
    /// The collected files that lie beside the document: name and path from it, `/` between folders. A link to another
    /// one is left out.
    pub documents: &'a [(String, String)],
}

/// The zoom of links that lead to a place on a page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LinkZoom {
    /// The one the viewer has.
    #[default]
    Keep,
    /// The whole page.
    Page,
    /// This factor (1: the size on paper).
    Factor(f32),
}

impl LinkZoom {
    /// `keep`, `page` or a percentage from 10 to 1600.
    pub fn parse(text: &str) -> Result<LinkZoom, String> {
        match text.trim().to_ascii_lowercase().as_str() {
            "" | "keep" => Ok(LinkZoom::Keep),
            "page" => Ok(LinkZoom::Page),
            percent => match percent.trim_end_matches('%').trim().parse::<f32>() {
                Ok(n) if (10.0..=1600.0).contains(&n) => Ok(LinkZoom::Factor(n / 100.0)),
                _ => Err(tr_fmt!("Unknown zoom {}: keep, page or 10 to 1600 percent", text)),
            },
        }
    }
}

/// How the bookmarks are arranged.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Bookmarks {
    /// By the page tree of the project.
    #[default]
    Structure,
    /// A group per page type, in the order their first pages have.
    PageType,
}

impl Bookmarks {
    pub const NAMES: [&'static str; 2] = ["structure", "page_type"];

    pub fn parse(text: &str) -> Result<Bookmarks, String> {
        match text.trim().to_ascii_lowercase().as_str() {
            "" | "structure" => Ok(Bookmarks::Structure),
            "page_type" => Ok(Bookmarks::PageType),
            _ => Err(tr_fmt!("Unknown order of the bookmarks: {}", text)),
        }
    }
}

/// A paper format with a margin that leaves room for the drawing.
#[derive(Clone, Copy, Debug)]
pub struct OnPaper {
    /// Short and long side, mm.
    sides: (f32, f32),
    margin: f32,
}

impl OnPaper {
    /// The least room, mm, a margin has to leave on the short side.
    const ROOM: f32 = 20.0;

    /// `paper` with `margin` mm on every side.
    pub fn new(paper: Paper, margin: f32) -> Result<OnPaper, String> {
        let sides = paper.size().ok_or_else(|| tr("The paper needs a format with a fixed size").to_string())?;
        if !(margin >= 0.0 && sides.0 - 2.0 * margin >= Self::ROOM) {
            return Err(tr_fmt!("A margin of {} mm leaves no room on {}", margin, paper.name()));
        }
        Ok(OnPaper { sides, margin })
    }

    /// A drawing of `width` × `height` mm on the paper, turned as the drawing is: as large as it fits, in the middle.
    fn fit(self, (width, height): (f32, f32)) -> Fit {
        let (short, long) = self.sides;
        let (w, h) = if width > height { (long, short) } else { (short, long) };
        let scale = ((w - 2.0 * self.margin) / width).min((h - 2.0 * self.margin) / height);
        Fit { size: (w * K, h * K), scale, left: (w - width * scale) / 2.0 * K, bottom: (h - height * scale) / 2.0 * K }
    }
}

/// Where the drawing of a page lies on its sheet, in points.
struct Fit {
    /// Width and height of the sheet.
    size: (f32, f32),
    scale: f32,
    left: f32,
    bottom: f32,
}

impl Fit {
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (self.left + x * self.scale, self.bottom + y * self.scale)
    }

    fn rect(&self, r: [f32; 4]) -> [f32; 4] {
        let ((l, b), (r, t)) = (self.point(r[0], r[1]), self.point(r[2], r[3]));
        [l, b, r, t]
    }
}

/// Entry of a page scaled to a paper: scale, left and bottom of the drawing and its height, in points.
pub(crate) const FIT_KEY: &str = "OEC_Fit";
/// The id of the project page a page shows, as text: comments made on it find the page in whatever selection, order
/// or language it was exported ([`crate::pdf_comments`]). Only in a project whose pages have an id each.
pub(crate) const PAGE_KEY: &str = "OEC_Page";

/// Points per millimetre.
const K: f32 = 72.0 / 25.4;

/// `application/pdf` → `application#2Fpdf` (PDF name syntax).
fn pdf_name(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c.to_string() } else { format!("#{:02X}", c as u32) }).collect()
}

/// WinAnsi code of a character (`?` if it has none).
fn win_ansi(c: char) -> u8 {
    match c {
        ' '..='~' => c as u8,
        '€' => 0x80,
        '…' => 0x85,
        '–' => 0x96,
        '—' => 0x97,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '\u{a0}'..='\u{ff}' => c as u8,
        _ => b'?',
    }
}

/// The action that opens the file at `path` from the document: a PDF in a window of the reader, anything else as a
/// relative address, which the reader hands to the system. No action starts a program.
fn open_file(path: &str) -> String {
    if path.to_ascii_lowercase().ends_with(".pdf") {
        let name: String = path.encode_utf16().map(|c| format!("{c:04X}")).collect();
        return format!("<< /S /GoToR /F << /Type /Filespec /F ({}) /UF <FEFF{name}> >> /D [0 /Fit] /NewWindow true >>", pdf_string(path));
    }
    let mut url = String::new();
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            url.push(b as char);
        } else {
            let _ = write!(url, "%{b:02X}");
        }
    }
    format!("<< /S /URI /URI ({url}) >>")
}

/// PDF string literal content.
fn pdf_string(text: &str) -> String {
    let mut out = String::new();
    for b in text.chars().map(win_ansi) {
        match b {
            b'(' | b')' | b'\\' => {
                out.push('\\');
                out.push(b as char);
            }
            32..=126 => out.push(b as char),
            _ => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out
}

/// A PDF text string with its delimiters (bookmarks, document information, file
/// names): a literal for printable ASCII, else UTF-16BE with byte order mark, since
/// readers take literals there as PDFDocEncoding, which lacks most letters (`ł`, `ő`, `Ω`).
fn text_string(text: &str) -> String {
    if text.chars().all(|c| matches!(c, ' '..='~')) {
        return format!("({})", pdf_string(text));
    }
    let hex: String = text.encode_utf16().map(|u| format!("{u:04X}")).collect();
    format!("<FEFF{hex}>")
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The layer of a line that belongs to no layer of the drawing.
fn ink_layer(ink: Ink) -> String {
    match ink {
        Ink::Wire | Ink::Highlight => tr("Wires"),
        Ink::Text => tr("Texts"),
        Ink::Frame | Ink::FrameText => tr("Frame"),
        Ink::CrossRef => tr("Cross references"),
        Ink::Error => tr("Errors"),
        Ink::Plate | Ink::Fill | Ink::Paper => tr("Fills"),
        _ => tr("Lines"),
    }
    .into()
}

fn rgb(ink: Ink) -> (f32, f32, f32) {
    match ink {
        Ink::Frame | Ink::FrameText => (0.33, 0.33, 0.33),
        Ink::CrossRef => (0.1, 0.24, 0.56),
        Ink::Error => (0.8, 0.0, 0.0),
        Ink::Paper => (1.0, 1.0, 1.0),
        Ink::Plate => (0.95, 0.95, 0.95),
        Ink::Fill => (0.86, 0.86, 0.86),
        Ink::Color([r, g, b]) => (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0),
        _ => (0.0, 0.0, 0.0),
    }
}

/// Room in mm left of and above the point a link leads to.
const LINK_ROOM: f32 = 40.0;

fn x(v: f32) -> f32 {
    v * K
}


/// A bitmap as PDF image: dictionary entries and the data in ASCII85. Equal images
/// are written once and shared by the pages that show them.
#[derive(PartialEq, Eq, Hash)]
struct PdfImage {
    dict: String,
    data: String,
    mask: Option<Box<PdfImage>>,
}

/// JPEG files go into the PDF unchanged; PNG pixels and alpha become image streams.
fn pdf_image(bytes: &[u8]) -> Option<PdfImage> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
            if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
                let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]);
                let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]);
                let space = match bytes[i + 9] {
                    1 => "DeviceGray",
                    3 => "DeviceRGB",
                    _ => return None,
                };
                return Some(PdfImage {
                    dict: format!("/Width {w} /Height {h} /ColorSpace /{space} /BitsPerComponent 8 /Filter [/ASCII85Decode /DCTDecode]"),
                    data: ascii85(bytes),
                    mask: None,
                });
            }
            i += 2 + len;
        }
        return None;
    }
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let size = reader.output_buffer_size()?;
    if size > 256 * 1024 * 1024 { return None; }
    let mut buffer = vec![0; size];
    let info = reader.next_frame(&mut buffer).ok()?;
    let (channels, alpha) = match info.color_type {
        png::ColorType::Grayscale => (1, false),
        png::ColorType::GrayscaleAlpha => (2, true),
        png::ColorType::Rgb => (3, false),
        png::ColorType::Rgba => (4, true),
        png::ColorType::Indexed => return None,
    };
    let mut pixels = Vec::new();
    let mut mask = Vec::new();
    for pixel in buffer[..info.buffer_size()].chunks_exact(channels) {
        pixels.extend_from_slice(&pixel[..channels - usize::from(alpha)]);
        if alpha { mask.push(pixel[channels - 1]); }
    }
    let stream = |data: &[u8], space: &str| PdfImage {
        dict: format!("/Width {} /Height {} /ColorSpace /{space} /BitsPerComponent 8 /Filter [/ASCII85Decode /FlateDecode]", info.width, info.height),
        data: ascii85(&miniz_oxide::deflate::compress_to_vec_zlib(data, 6)),
        mask: None,
    };
    let mut image = stream(&pixels, if channels <= 2 { "DeviceGray" } else { "DeviceRGB" });
    if alpha { image.mask = Some(Box::new(stream(&mask, "DeviceGray"))); }
    Some(image)
}

/// Collects the content stream and the links of one page.
#[derive(Default)]
pub struct PdfDraw {
    /// Paper height in mm (PDF y runs upwards).
    h: f32,
    ops: String,
    /// (x0, y0, x1, y1 in PDF units, target page index, point of the target page in mm)
    links: Vec<([f32; 4], usize, Option<P>)>,
    /// (rectangle in PDF units, URL) of the hyperlinks.
    urls: Vec<([f32; 4], String)>,
    /// (rectangle in PDF units, name) of the links to collected files.
    documents: Vec<([f32; 4], String)>,
    /// Bitmaps used by the page (`/Im0`, `/Im1` …).
    images: Vec<PdfImage>,
    /// Shapes the page repeats (`/V0`, `/V1` …): what tells them apart, their bounds in PDF units and their drawing.
    shapes: Vec<(u64, [f32; 4], String)>,
    /// Glyphs of the embedded font used on the page, with their characters.
    glyphs: BTreeMap<u16, char>,
    /// Glyphs of the fallback fonts (F6 …) used on the page, by font number.
    fallback_glyphs: BTreeMap<u8, BTreeMap<u16, char>>,
    /// All text in the embedded font (PDF/A).
    pdfa: bool,
    /// Wrap the drawing in optional content groups.
    layers: bool,
    /// Layer of the drawing the following elements belong to.
    user_layer: Option<String>,
    /// Ink whose group the next element belongs to, when a plot style changed its ink.
    group: Option<Ink>,
    /// Layers used on the page (`/L0 BDC` …) in order of first use.
    used: Vec<String>,
    /// The layer whose marked content is open.
    open: Option<usize>,
}

impl PdfDraw {
    fn y(&self, v: f32) -> f32 {
        (self.h - v) * K
    }

    /// The embedded font a text is set in (PDF/A, letters beyond WinAnsi); none: Helvetica.
    fn font_for(&self, text: &str) -> Option<&'static Font<'static>> {
        unicode_font().filter(|_| self.pdfa || needs_unicode(text))
    }

    /// Width in mm of `text` set in `font` (none: the standard fonts) with the style `st`.
    fn width(&self, text: &str, st: &TextStyle, font: Option<&'static Font<'static>>, mono: bool) -> f32 {
        let fs = font_size(st, font, mono);
        let w = match font {
            Some(f) => {
                let fallbacks = fallbacks();
                text.chars()
                    .map(|c| advance(f, c, &fallbacks))
                    .sum::<f32>()
                    * fs
                    / K
            }
            None if mono => text.chars().count() as f32 * 0.6 * fs / K,
            None => openecraft_core::text::drawn_width(text, st.size * K, st.bold) / K,
        };
        w * st.width
    }

    /// Continues in the layer of the element (`ink` if the drawing names none).
    fn enter(&mut self, ink: Option<Ink>) {
        let ink = self.group.take().or(ink);
        if !self.layers {
            return;
        }
        let name = match (&self.user_layer, ink) {
            (Some(n), _) => n.clone(),
            (None, Some(i)) => ink_layer(i),
            (None, None) => tr("Images").into(),
        };
        let k = self.used.iter().position(|u| *u == name).unwrap_or_else(|| {
            self.used.push(name);
            self.used.len() - 1
        });
        if self.open != Some(k) {
            self.leave();
            let _ = writeln!(self.ops, "/OC /L{k} BDC");
            self.open = Some(k);
        }
    }

    fn leave(&mut self) {
        if self.open.take().is_some() {
            self.ops.push_str("EMC
");
        }
    }

    fn stroke(&mut self, width: f32, ink: Ink, dashed: bool) {
        let (r, g, b) = rgb(ink);
        let dash = if dashed { "[4.25 2.83] 0 d" } else { "[] 0 d" };
        let _ = write!(self.ops, "{r:.3} {g:.3} {b:.3} RG {:.3} w {dash} ", width.max(0.1) * K);
    }

    fn fill(&mut self, ink: Ink) {
        let (r, g, b) = rgb(ink);
        let _ = write!(self.ops, "{r:.3} {g:.3} {b:.3} rg ");
    }

    fn path(&mut self, pts: &[P]) {
        for (i, q) in pts.iter().enumerate() {
            let _ = write!(self.ops, "{:.2} {:.2} {} ", x(q.x), self.y(q.y), if i == 0 { "m" } else { "l" });
        }
    }
}

impl Draw for PdfDraw {
    fn shapes(&mut self, shapes: &openecraft_core::render::Shapes, draw: &dyn Fn(&mut dyn Draw)) -> bool {
        self.enter(Some(shapes.ink));
        let (key, b) = (shapes.outline)();
        let k = self.shapes.iter().position(|s| s.0 == key).unwrap_or_else(|| {
            let mut d = PdfDraw::default();
            draw(&mut d);
            self.shapes.push((key, [x(b.min.x), d.y(b.max.y), x(b.max.x), d.y(b.min.y)], d.ops));
            self.shapes.len() - 1
        });
        let (px, py) = (x(shapes.at.x), self.y(shapes.at.y));
        let _ = writeln!(self.ops, "q 1 0 0 1 {px:.2} {py:.2} cm /V{k} Do Q");
        true
    }

    fn group(&mut self, ink: Ink) {
        self.group = Some(ink);
    }

    fn layer(&mut self, name: Option<&str>) {
        self.user_layer = name.filter(|n| !n.is_empty()).map(String::from);
    }

    fn line(&mut self, a: P, b: P, width: f32, ink: Ink, dashed: bool) {
        self.enter(Some(ink));
        self.stroke(width, ink, dashed);
        self.path(&[a, b]);
        self.ops.push_str("S\n");
    }

    fn poly(&mut self, pts: &[P], closed: bool, width: f32, ink: Ink, fill: bool) {
        if pts.len() < 2 {
            return;
        }
        self.enter(Some(ink));
        if fill {
            self.fill(ink);
        }
        if !fill || width > 0.0 {
            self.stroke(width, ink, false);
        }
        self.path(pts);
        let op = match (fill, width > 0.0, closed) {
            (true, true, _) => "b",
            (true, false, _) => "f",
            (false, _, true) => "s",
            (false, _, false) => "S",
        };
        self.ops.push_str(op);
        self.ops.push('\n');
    }

    fn curve(&mut self, pieces: &[openecraft_core::geom::Cubic], closed: bool, width: f32, ink: Ink, fill: bool) {
        let Some(first) = pieces.first() else { return };
        self.enter(Some(ink));
        if fill {
            self.fill(ink);
        }
        if !fill || width > 0.0 {
            self.stroke(width, ink, false);
        }
        let _ = write!(self.ops, "{:.2} {:.2} m ", x(first[0].x), self.y(first[0].y));
        for c in pieces {
            let _ = write!(self.ops, "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c ", x(c[1].x), self.y(c[1].y), x(c[2].x), self.y(c[2].y), x(c[3].x), self.y(c[3].y));
        }
        let op = match (fill, width > 0.0, closed) {
            (true, true, _) => "b",
            (true, false, _) => "f",
            (false, _, true) => "s",
            (false, _, false) => "S",
        };
        self.ops.push_str(op);
        self.ops.push('\n');
    }

    fn circle(&mut self, c: P, r: f32, width: f32, ink: Ink, fill: bool) {
        self.enter(Some(ink));
        // Four Bézier arcs.
        let (cx, cy, r) = (x(c.x), self.y(c.y), r * K);
        let k = 0.552_284_8 * r;
        if fill {
            self.fill(ink);
        } else {
            self.stroke(width, ink, false);
        }
        let _ = writeln!(
            self.ops,
            "{:.2} {:.2} m {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {}",
            cx + r, cy,
            cx + r, cy + k, cx + k, cy + r, cx, cy + r,
            cx - k, cy + r, cx - r, cy + k, cx - r, cy,
            cx - r, cy - k, cx - k, cy - r, cx, cy - r,
            cx + k, cy - r, cx + r, cy - k, cx + r, cy,
            if fill { "f" } else { "s" }
        );
    }

    fn text(&mut self, pos: P, text: &str, size: f32, h: Anchor, v: VAnchor, ink: Ink) {
        self.styled_text(pos, text, &TextStyle::plain(size, h, v), ink);
    }

    fn styled_text(&mut self, pos: P, text: &str, st: &TextStyle, ink: Ink) {
        if text.is_empty() {
            return;
        }
        let font = self.font_for(text);
        // Courier (FM1 ..) for the mono font where no embedded font is used.
        let mono = st.font == openecraft_core::model::PropFont::Mono && font.is_none();
        let fs = font_size(st, font, mono);
        let family = if mono { "FM" } else { "F" };
        let fallbacks = if font.is_some() { fallbacks() } else { Vec::new() };
        let w = self.width(text, st, font, mono);
        // Narrow or wide letters: the horizontal scaling of the text state.
        let tz = if st.width != 1.0 { format!("{:.1} Tz ", st.width * 100.0) } else { String::new() };
        let dx = match st.h {
            Anchor::Left => 0.0,
            Anchor::Center => -w / 2.0,
            Anchor::Right => -w,
        };
        let dy = st.size * openecraft_core::render::baseline(st.v);
        self.enter(Some(ink));
        // Start of the baseline, turned with the text around its anchor.
        let start = pos + openecraft_core::text::rotate(p(dx, dy), st.angle);
        let face = match (st.bold, st.italic) {
            (false, false) => 1,
            (true, false) => 2,
            (false, true) => 3,
            (true, true) => 4,
        };
        self.fill(ink);
        if let Some(f) = font {
            // Runs of the bundled font (F5) and of the fallback fonts (F6 …).
            let mut runs: Vec<(u8, String)> = Vec::new();
            for c in text.chars() {
                let (mut slot, mut ff) = font_of(f, c, &fallbacks);
                let (mut c, mut g) = (c, ff.glyph(c));
                // PDF/A forbids .notdef: a character no font has becomes a question mark.
                if g == 0 && self.pdfa {
                    (slot, ff, c) = (5, f, '?');
                    g = ff.glyph(c);
                }
                if slot == 5 {
                    self.glyphs.entry(g).or_insert(c);
                } else {
                    self.fallback_glyphs.entry(slot).or_default().entry(g).or_insert(c);
                }
                match runs.last_mut() {
                    Some((s, hex)) if *s == slot => {
                        let _ = write!(hex, "{g:04X}");
                    }
                    _ => runs.push((slot, format!("{g:04X}"))),
                }
            }
            let gids: String = runs.iter().map(|(slot, hex)| format!("/F{slot} {fs:.2} Tf <{hex}> Tj ")).collect();
            // Bold: filled and stroked outlines; italic: slanted text space.
            let (s, c) = st.angle.to_radians().sin_cos();
            let k = if st.italic { 0.2 } else { 0.0 };
            let (r, g, b) = rgb(ink);
            let bold = if st.bold { format!("{r:.3} {g:.3} {b:.3} RG {:.3} w 2 Tr ", fs * 0.03) } else { String::new() };
            let _ = writeln!(
                self.ops,
                "BT {tz}{bold}{c:.4} {s:.4} {:.4} {:.4} {:.2} {:.2} Tm {gids}{}ET",
                k * c - s,
                k * s + c,
                x(start.x),
                self.y(start.y),
                if st.bold { "0 Tr " } else { "" }
            );
        } else if st.angle == 0.0 {
            let _ = writeln!(self.ops, "BT {tz}/{family}{face} {fs:.2} Tf {:.2} {:.2} Td ({}) Tj ET", x(start.x), self.y(start.y), pdf_string(text));
        } else {
            let (s, c) = st.angle.to_radians().sin_cos();
            let _ = writeln!(self.ops, "BT {tz}/{family}{face} {fs:.2} Tf {c:.4} {s:.4} {:.4} {c:.4} {:.2} {:.2} Tm ({}) Tj ET", -s, x(start.x), self.y(start.y), pdf_string(text));
        }
        if st.underline {
            let a = start + openecraft_core::text::rotate(p(0.0, st.size * 0.15), st.angle);
            self.line(a, a + openecraft_core::text::rotate(p(w, 0.0), st.angle), st.size * 0.06, ink, false);
        }
    }

    fn link(&mut self, min: P, max: P, page: usize) {
        self.links.push(([x(min.x), self.y(max.y), x(max.x), self.y(min.y)], page, None));
    }

    fn measure(&self, part: &str, text: &str, size: f32) -> f32 {
        self.width(part, &TextStyle::plain(size, Anchor::Left, VAnchor::Middle), self.font_for(text), false)
    }

    /// As [`PdfDraw::width`] measures each beginning.
    fn measure_to(&self, text: &str, ends: &[usize], size: f32) -> Vec<f32> {
        let Some(f) = self.font_for(text) else {
            return openecraft_core::text::drawn_widths(text, ends, size * K, false).into_iter().map(|w| w / K).collect();
        };
        let fs = font_size(&TextStyle::plain(size, Anchor::Left, VAnchor::Middle), Some(f), false);
        let fallbacks = fallbacks();
        openecraft_core::text::sums_to(text, ends, |c| advance(f, c, &fallbacks)).into_iter().map(|w| w * fs / K).collect()
    }

    fn link_at(&mut self, min: P, max: P, page: usize, at: P) {
        self.links.push(([x(min.x), self.y(max.y), x(max.x), self.y(min.y)], page, Some(at)));
    }

    fn link_url(&mut self, min: P, max: P, url: &str) {
        self.urls.push(([x(min.x), self.y(max.y), x(max.x), self.y(min.y)], url.to_string()));
    }

    fn link_document(&mut self, min: P, max: P, name: &str) {
        self.documents.push(([x(min.x), self.y(max.y), x(max.x), self.y(min.y)], name.to_string()));
    }

    fn image_quad(&mut self, img: &openecraft_core::model::ImageItem, corners: &[P; 4]) {
        let Some(pi) = img.file.bytes().ok().and_then(|b| pdf_image(&b)) else {
            openecraft_core::render::image_placeholder(self, img);
            return;
        };
        self.enter(None);
        let u = corners[2] - corners[3];
        let v = corners[0] - corners[3];
        let n = self.images.len();
        self.images.push(pi);
        let _ = writeln!(self.ops, "q {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} cm /Im{n} Do Q",
            u.x * K, -u.y * K, v.x * K, -v.y * K, x(corners[3].x), self.y(corners[3].y));
    }

    fn image(&mut self, img: &openecraft_core::model::ImageItem) {
        let Some(pi) = img.file.bytes().ok().and_then(|b| pdf_image(&b)) else {
            openecraft_core::render::image_placeholder(self, img);
            return;
        };
        self.enter(None);
        let r = openecraft_core::geom::R::from_points(img.a, img.b);
        let n = self.images.len();
        self.images.push(pi);
        let _ = writeln!(self.ops, "q {:.2} 0 0 {:.2} {:.2} {:.2} cm /Im{n} Do Q", r.width() * K, r.height() * K, x(r.min.x), self.y(r.max.y));
    }
}

/// Builds the PDF objects and the cross reference table.
struct Writer {
    out: String,
    offsets: Vec<usize>,
}

impl Writer {
    fn obj(&mut self, n: usize, body: &str) {
        if self.offsets.len() <= n {
            self.offsets.resize(n + 1, 0);
        }
        self.offsets[n] = self.out.len();
        let _ = write!(self.out, "{n} 0 obj\n{body}\nendobj\n");
    }
}

/// Writes the embedded font as objects `obj` … `obj + 4`: Type0 font, CID font, font
/// descriptor, font file (subset, compressed) and ToUnicode map.
/// Embeds a font with the glyphs used (five objects from `next`); `None` without font
/// or glyphs.
fn embed_font(w: &mut Writer, next: &mut usize, font: Option<&Font>, glyphs: &BTreeMap<u16, char>, name: &str) -> Option<usize> {
    let f = font.filter(|_| !glyphs.is_empty())?;
    let obj = *next;
    *next += 5;
    write_unicode_font(w, obj, f, glyphs, name);
    Some(obj)
}

/// Embeds the fallback fonts the pages use; returns their font resources (`/F6 n 0 R` …).
fn embed_fallback_fonts(w: &mut Writer, next: &mut usize, pages: &[PdfDraw]) -> String {
    let mut fallback_glyphs: BTreeMap<u8, BTreeMap<u16, char>> = BTreeMap::new();
    for d in pages {
        for (slot, glyphs) in &d.fallback_glyphs {
            fallback_glyphs.entry(*slot).or_default().extend(glyphs.iter().map(|(g, c)| (*g, *c)));
        }
    }
    let mut refs = String::new();
    for (slot, glyphs) in &fallback_glyphs {
        let (font, name) = match slot.checked_sub(FALLBACK_SLOT + 1) {
            None => (fallback_font(), "OECFBK+Fallback".to_string()),
            Some(i) => (cjk_fonts()[i as usize].as_ref(), format!("OECCJK+{}", openecraft_fonts::CJK[i as usize].name)),
        };
        if let Some(obj) = embed_font(w, next, font, glyphs, &name) {
            let _ = write!(refs, " /F{slot} {obj} 0 R");
        }
    }
    refs
}

fn write_unicode_font(w: &mut Writer, obj: usize, f: &Font, glyphs: &BTreeMap<u16, char>, name: &str) {
    let name = name.replace(' ', "");
    let name = name.as_str();
    let scale = 1000.0 / f.units_per_em as f32;
    let (cid, desc, file, map) = (obj + 1, obj + 2, obj + 3, obj + 4);
    w.obj(obj, &format!("<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{cid} 0 R] /ToUnicode {map} 0 R >>"));
    let widths: Vec<String> = glyphs.keys().map(|g| format!("{g} [{:.0}]", f.advance(*g) as f32 * scale)).collect();
    w.obj(
        cid,
        &format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {desc} 0 R /DW 500 /W [{}] /CIDToGIDMap /Identity >>",
            widths.join(" ")
        ),
    );
    let b = f.bbox.map(|v| (v as f32 * scale).round() as i32);
    w.obj(
        desc,
        &format!(
            "<< /Type /FontDescriptor /FontName /{name} /Flags 32 /FontBBox [{} {} {} {}] /ItalicAngle 0 /Ascent {:.0} /Descent {:.0} /CapHeight {:.0} /StemV 70 /FontFile2 {file} 0 R >>",
            b[0],
            b[1],
            b[2],
            b[3],
            f.ascent as f32 * scale,
            f.descent as f32 * scale,
            f.cap_height as f32 * scale
        ),
    );
    let subset = f.subset(&glyphs.keys().copied().collect());
    let data = ascii85(&miniz_oxide::deflate::compress_to_vec_zlib(&subset, 9));
    w.obj(file, &format!("<< /Length {} /Length1 {} /Filter [/ASCII85Decode /FlateDecode] >>\nstream\n{data}\nendstream", data.len(), subset.len()));
    let mut cmap = String::from("/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def /CMapName /OEC-UCS def /CMapType 2 def\n1 begincodespacerange <0000> <FFFF> endcodespacerange\n");
    let entries: Vec<(&u16, &char)> = glyphs.iter().collect();
    for chunk in entries.chunks(100) {
        let _ = writeln!(cmap, "{} beginbfchar", chunk.len());
        for (g, c) in chunk {
            let mut units = [0u16; 2];
            let hex: String = c.encode_utf16(&mut units).iter().map(|u| format!("{u:04X}")).collect();
            let _ = writeln!(cmap, "<{g:04X}> <{hex}>");
        }
        cmap.push_str("endbfchar\n");
    }
    cmap.push_str("endcmap CMapName currentdict /CMap defineresource pop end end\n");
    w.obj(map, &format!("<< /Length {} >>\nstream\n{cmap}\nendstream", cmap.len()));
}

/// The XMP metadata stream of a PDF/A-3b file.
fn xmp(title: &str) -> String {
    let title = xml(title);
    let packet = format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
<rdf:Description rdf:about=\"\" xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\"><pdfaid:part>3</pdfaid:part><pdfaid:conformance>B</pdfaid:conformance></rdf:Description>\n\
<rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{title}</rdf:li></rdf:Alt></dc:title></rdf:Description>\n\
<rdf:Description rdf:about=\"\" xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\"><pdf:Producer>OpenECraft</pdf:Producer></rdf:Description>\n\
</rdf:RDF></x:xmpmeta>\n<?xpacket end=\"w\"?>"
    );
    format!("<< /Type /Metadata /Subtype /XML /Length {} >>\nstream\n{packet}\nendstream", packet.len())
}

/// All pages as PDF, drawn with the host's analysis (its reports, its index).
pub fn document_with(prj: &Project, an: &Analysis) -> String {
    document_pages(prj, an, &(0..prj.pages.len()).collect::<Vec<_>>())
}

/// A bookmark: a page (its place in the selection) or a group of the page tree.
enum Outline {
    Page(usize),
    Group(String, Vec<Outline>),
}

impl Outline {
    /// The bookmark with the pages `by` places further on.
    fn moved(self, by: usize) -> Outline {
        match self {
            Outline::Page(k) => Outline::Page(k + by),
            Outline::Group(title, nodes) => Outline::Group(title, nodes.into_iter().map(|o| o.moved(by)).collect()),
        }
    }
}

/// The bookmarks of the pages `sel`: one per page, grouped by the page tree when the
/// project chooses its levels (`openecraft_core::page_tree`).
fn outline_nodes(prj: &Project, sel: &[usize]) -> Vec<Outline> {
    if openecraft_core::page_tree::levels(&prj.structures).is_empty() {
        return (0..sel.len()).map(Outline::Page).collect();
    }
    let place: BTreeMap<usize, usize> = sel.iter().enumerate().map(|(k, &i)| (i, k)).collect();
    fn group(prj: &Project, g: &openecraft_core::page_tree::Group, place: &BTreeMap<usize, usize>) -> Vec<Outline> {
        g.pages.iter().map(|i| Outline::Page(place[i])).chain(g.children.iter().map(|c| Outline::Group(openecraft_core::page_tree::title(prj, c), group(prj, c, place)))).collect()
    }
    openecraft_core::page_tree::tree(prj, sel)
        .iter()
        .flat_map(|g| if g.designation.is_empty() { group(prj, g, &place) } else { vec![Outline::Group(openecraft_core::page_tree::title(prj, g), group(prj, g, &place))] })
        .collect()
}

/// The text of the bookmark of page `i`, in one line: what `pattern` gives, without a value the full name and the description.
fn page_title(prj: &Project, i: usize, pattern: &str) -> String {
    let own = openecraft_core::forms::fill(pattern, prj, i).split_whitespace().collect::<Vec<_>>().join(" ");
    if own.is_empty() {
        return format!("{} {}", prj.page_full_name(&prj.pages[i]), prj.pages[i].description).trim().to_string();
    }
    own
}

/// The bookmarks of the pages `sel` in a group per page type.
fn outline_by_type(prj: &Project, sel: &[usize]) -> Vec<Outline> {
    let mut groups: Vec<(String, String, Vec<Outline>)> = Vec::new();
    for (k, &i) in sel.iter().enumerate() {
        let t = prj.page_type(&prj.pages[i]);
        match groups.iter_mut().find(|(key, ..)| *key == t.key) {
            Some((.., pages)) => pages.push(Outline::Page(k)),
            None => groups.push((t.key.clone(), t.title(), vec![Outline::Page(k)])),
        }
    }
    groups.into_iter().map(|(_, title, pages)| Outline::Group(title, pages)).collect()
}

/// Writes the bookmarks below `parent`: a page's is the third object of the page, a
/// group's a new one. Returns the first and last object and the number of bookmarks.
fn write_outline(w: &mut Writer, next: &mut usize, nodes: &[Outline], parent: usize, titles: &[String], page_obj: &dyn Fn(usize) -> usize) -> (usize, usize, usize) {
    let ids: Vec<usize> = nodes
        .iter()
        .map(|o| match o {
            Outline::Page(k) => page_obj(*k) + 2,
            Outline::Group(..) => {
                *next += 1;
                *next - 1
            }
        })
        .collect();
    fn first_page(o: &Outline) -> usize {
        match o {
            Outline::Page(k) => *k,
            Outline::Group(_, c) => c.first().map_or(0, first_page),
        }
    }
    let mut count = 0;
    for (j, o) in nodes.iter().enumerate() {
        let (title, inner) = match o {
            Outline::Page(k) => (titles[*k].as_str(), String::new()),
            Outline::Group(title, children) => {
                let (first, last, n) = write_outline(w, next, children, ids[j], titles, page_obj);
                count += n;
                (title.as_str(), format!(" /First {first} 0 R /Last {last} 0 R /Count {n}"))
            }
        };
        let mut bookmark = format!("<< /Title {} /Parent {parent} 0 R /Dest [{} 0 R /Fit]{inner}", text_string(title), page_obj(first_page(o)));
        if j > 0 {
            let _ = write!(bookmark, " /Prev {} 0 R", ids[j - 1]);
        }
        if j + 1 < nodes.len() {
            let _ = write!(bookmark, " /Next {} 0 R", ids[j + 1]);
        }
        bookmark.push_str(" >>");
        w.obj(ids[j], &bookmark);
        count += 1;
    }
    (ids.first().copied().unwrap_or(0), ids.last().copied().unwrap_or(0), count)
}

/// One optional content group per layer the pages use, shared by the pages; returns the
/// first object and the names.
fn write_layers<'a>(w: &mut Writer, next: &mut usize, pages: &'a [PdfDraw]) -> (usize, Vec<&'a String>) {
    let mut names: Vec<&String> = Vec::new();
    for n in pages.iter().flat_map(|d| &d.used) {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    let first = *next;
    *next += names.len();
    for (k, n) in names.iter().enumerate() {
        w.obj(first + k, &format!("<< /Type /OCG /Name {} >>", text_string(n)));
    }
    (first, names)
}

/// Writes a file attached to a document page and its specification; returns its name
/// and the specification object.
fn write_file(w: &mut Writer, next: &mut usize, (file_name, mime): (&str, &str), bytes: &[u8], pdfa: bool) -> (String, usize) {
    let (file, spec) = (*next, *next + 1);
    *next += 2;
    let data = ascii85(bytes);
    w.obj(
        file,
        &format!("<< /Type /EmbeddedFile /Subtype /{} /Filter /ASCII85Decode /Length {} /Params << /Size {} >> >>
stream
{data}
endstream", pdf_name(mime), data.len(), bytes.len()),
    );
    let name = text_string(file_name);
    let relationship = if pdfa { " /AFRelationship /Data" } else { "" };
    w.obj(spec, &format!("<< /Type /Filespec /F ({}) /UF {name} /EF << /F {file} 0 R >>{relationship} >>", pdf_string(file_name)));
    (name, spec)
}

/// Writes the annotation of the icon of an attached file, of its specification `spec`;
/// returns its object.
fn write_attachment(w: &mut Writer, next: &mut usize, file_name: &str, spec: usize, frame: &openecraft_core::frame::PlotFrame, fit: &Fit, pdfa: bool) -> usize {
    let (min, max) = openecraft_core::document::icon_area(frame);
    let name = text_string(file_name);
    let annot = *next;
    *next += 1;
    // PDF/A wants an appearance (a frame around the icon) and prints annotations.
    let (flags, appearance) = if pdfa {
        let (iw, ih) = ((max.x - min.x) * K, (max.y - min.y) * K);
        let ops = format!("0 0 0 RG 0.5 w 0.25 0.25 {:.2} {:.2} re S", iw - 0.5, ih - 0.5);
        w.obj(*next, &format!("<< /Type /XObject /Subtype /Form /BBox [0 0 {iw:.2} {ih:.2}] /Length {} >>
stream
{ops}
endstream", ops.len()));
        *next += 1;
        (" /F 4", format!(" /AP << /N {} 0 R >>", *next - 1))
    } else {
        ("", String::new())
    };
    let rect = fit.rect([min.x * K, (frame.height() - max.y) * K, max.x * K, (frame.height() - min.y) * K]);
    w.obj(
        annot,
        &format!(
            "<< /Type /Annot /Subtype /FileAttachment /Rect [{:.2} {:.2} {:.2} {:.2}] /FS {spec} 0 R /Contents {name} /Name /Paperclip{flags}{appearance} >>",
            rect[0], rect[1], rect[2], rect[3]
        ),
    );
    annot
}

/// The catalog, the cross reference table and the trailer; for PDF/A also the output
/// intent and the file identifier. `layers` is the first group object and the names.
fn finish(mut w: Writer, next: usize, pdfa: bool, names: &str, layers: (usize, &[&String]), files: &[String]) -> String {
    let (ocg, layer_names) = layers;
    let mut extras = String::new();
    if !layer_names.is_empty() {
        let all: Vec<String> = (0..layer_names.len()).map(|k| format!("{} 0 R", ocg + k)).collect();
        let _ = write!(extras, " /OCProperties << /OCGs [{0}] /D << /Name {1} /Order [{0}] >> >>", all.join(" "), text_string(tr("Layers")));
    }
    if pdfa {
        let (icc, intent) = (next, next + 1);
        let data = ascii85(&miniz_oxide::deflate::compress_to_vec_zlib(&srgb::profile(), 9));
        w.obj(icc, &format!("<< /Length {} /N 3 /Filter [/ASCII85Decode /FlateDecode] >>\nstream\n{data}\nendstream", data.len()));
        w.obj(intent, &format!("<< /Type /OutputIntent /S /GTS_PDFA1 /OutputConditionIdentifier (sRGB) /RegistryName (http://www.color.org) /Info (sRGB IEC61966-2.1) /DestOutputProfile {icc} 0 R >>"));
        let _ = write!(extras, " /Metadata 3 0 R /OutputIntents [{intent} 0 R]");
        if !files.is_empty() {
            let _ = write!(extras, " /AF [{}]", files.join(" "));
        }
    }
    w.obj(1, &format!("<< /Type /Catalog /Pages 2 0 R /Outlines 4 0 R /PageMode /UseOutlines{names}{extras} >>"));
    let xref = w.out.len();
    let count = w.offsets.len();
    let _ = writeln!(w.out, "xref\n0 {count}\n0000000000 65535 f ");
    for off in &w.offsets[1..] {
        let _ = writeln!(w.out, "{off:010} 00000 n ");
    }
    // The identifier PDF/A asks for: a hash of the file, for the first version twice.
    let id = if pdfa {
        let hash = |seed: u64| w.out.bytes().fold(seed, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        format!(" /ID [<{0:016X}{1:016X}> <{0:016X}{1:016X}>]", hash(0xcbf2_9ce4_8422_2325), hash(0x8422_2325_cbf2_9ce4))
    } else {
        String::new()
    };
    let _ = write!(w.out, "trailer\n<< /Size {count} /Root 1 0 R /Info 5 0 R{id} >>\nstartxref\n{xref}\n%%EOF\n");
    w.out
}


/// The PDF of the pages `sel` (indices in project order); links to pages left out are
/// dropped.
pub fn document_pages(prj: &Project, an: &Analysis, sel: &[usize]) -> String {
    document_pages_with(prj, an, sel, Options::default())
}

/// The PDF of the pages `sel` with the `options` (PDF/A, layers).
pub fn document_pages_with(prj: &Project, an: &Analysis, sel: &[usize], options: Options) -> String {
    document_pages_in(prj, an, sel, options, &|_| Opts::default(), &|_, _| {})
}

/// The PDF of the pages `sel`, each drawn with its `opts` and with what `over` draws
/// on top of it.
pub fn document_pages_drawn(prj: &Project, an: &Analysis, sel: &[usize], opts: &dyn Fn(usize) -> Opts, over: &dyn Fn(&mut dyn Draw, usize)) -> String {
    document_pages_in(prj, an, sel, Options::default(), opts, over)
}

/// The pages of a project drawn in one language, for a document of several ([`document_of_parts`]).
pub struct Part {
    /// The bookmark above those of the pages.
    title: String,
    pages: Vec<PdfDraw>,
    /// Width and height of the pages, mm.
    sizes: Vec<(f32, f32)>,
    /// The bookmark of each page.
    titles: Vec<String>,
    nodes: Vec<Outline>,
    /// The page of the project each shows; none: a page of a device.
    shows: Vec<Option<usize>>,
}

/// The pages `sel` of `prj`, which is in the language of the part, under the bookmark `title`.
pub fn part(prj: &Project, an: &Analysis, sel: &[usize], options: Options, title: String) -> Part {
    part_in(prj, an, sel, options, title, &|_| Opts::default(), &|_, _| {})
}

fn part_in(prj: &Project, an: &Analysis, sel: &[usize], options: Options, title: String, opts: &dyn Fn(usize) -> Opts, over: &dyn Fn(&mut dyn Draw, usize)) -> Part {
    let Options { pdfa, layers, output, bookmarks, .. } = options;
    let idx = &an.index;
    let devices = options.devices.map(|choice| device_pages::pages(prj, an, sel, choice)).unwrap_or_default();
    let areas = device_pages::links(prj, an, sel, &devices, options.jump_chain);
    let mut pages: Vec<PdfDraw> = sel
        .iter()
        .map(|&i| {
            let mut d = PdfDraw { h: openecraft_core::frame::of_page(prj, i).height(), pdfa, layers, ..Default::default() };
            if PlotDraw::needed(prj, output) {
                let mut plot = PlotDraw::new(&mut d, prj, output);
                draw_page(&mut plot, prj, idx, an, i, &opts(i));
                over(&mut plot, i);
            } else {
                draw_page(&mut d, prj, idx, an, i, &opts(i));
                over(&mut d, i);
            }
            d.leave();
            // Below the links of the drawing, which a large symbol (a card) surrounds.
            let drawn = std::mem::take(&mut d.links);
            for (r, to) in areas.get(&i).into_iter().flatten() {
                match to {
                    device_pages::Target::Device(k) => d.link(r.min, r.max, prj.pages.len() + k),
                    device_pages::Target::Place(page, at) => d.link_at(r.min, r.max, *page, *at),
                }
            }
            d.links.extend(drawn);
            d
        })
        .collect();
    for page in &devices {
        let mut d = PdfDraw { h: device_pages::SHEET.1, pdfa, layers, ..Default::default() };
        if PlotDraw::needed(prj, output) {
            device_pages::draw(&mut PlotDraw::new(&mut d, prj, output), prj, page);
        } else {
            device_pages::draw(&mut d, prj, page);
        }
        d.leave();
        pages.push(d);
    }
    // The links to pages of the project and, numbered after them, of devices lead to places in the part.
    let place: BTreeMap<usize, usize> = sel.iter().enumerate().rev().map(|(k, &i)| (i, k)).chain((0..devices.len()).map(|k| (prj.pages.len() + k, sel.len() + k))).collect();
    for d in &mut pages {
        d.links.retain_mut(|link| place.get(&link.1).map(|k| link.1 = *k).is_some());
    }
    let mut sizes: Vec<(f32, f32)> = sel.iter().map(|&i| openecraft_core::frame::of_page(prj, i)).map(|f| (f.width(), f.height())).collect();
    sizes.extend(devices.iter().map(|_| device_pages::SHEET));
    // A pattern can name the columns of the pages: counted once.
    let mut titles: Vec<String> = openecraft_core::frame::with_column_offsets(prj, || sel.iter().map(|&i| page_title(prj, i, options.bookmark_text)).collect());
    titles.extend(devices.iter().map(|d| d.title()));
    let mut nodes = match bookmarks {
        Bookmarks::Structure => outline_nodes(prj, sel),
        Bookmarks::PageType => outline_by_type(prj, sel),
    };
    if !devices.is_empty() {
        nodes.push(Outline::Group(tr("Devices").into(), (0..devices.len()).map(|k| Outline::Page(sel.len() + k)).collect()));
    }
    let shows = sel.iter().map(|&i| Some(i)).chain(devices.iter().map(|_| None)).collect();
    Part { title, pages, sizes, titles, nodes, shows }
}

fn document_pages_in(prj: &Project, an: &Analysis, sel: &[usize], options: Options, opts: &dyn Fn(usize) -> Opts, over: &dyn Fn(&mut dyn Draw, usize)) -> String {
    document_of_parts(prj, vec![part_in(prj, an, sel, options, String::new(), opts, over)], options)
}

/// The ids of the pages of the project the pages show; none when pages of the project share one or lack it (old files).
fn page_ids(prj: &Project, shows: &[Option<usize>]) -> Vec<Option<u64>> {
    let all: std::collections::BTreeSet<u64> = prj.pages.iter().map(|p| p.id).collect();
    if all.len() < prj.pages.len() || all.contains(&0) {
        return vec![None; shows.len()];
    }
    shows.iter().map(|i| i.map(|i| prj.pages[i].id)).collect()
}

/// The document of `parts`, the same pages of `prj` in a language each: one after the other, the links of a part
/// within it, several each with their bookmarks below their title. A file a page carries is in the document once.
pub fn document_of_parts(prj: &Project, parts: Vec<Part>, options: Options) -> String {
    let several = parts.len() > 1;
    let (mut pages, mut sizes, mut titles, mut nodes, mut shows) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for mut part in parts {
        part.pages.iter_mut().flat_map(|d| &mut d.links).for_each(|link| link.1 += pages.len());
        shows.extend(part.shows);
        let own: Vec<Outline> = part.nodes.into_iter().map(|o| o.moved(pages.len())).collect();
        if several && !own.is_empty() {
            nodes.push(Outline::Group(part.title, own));
        } else {
            nodes.extend(own);
        }
        pages.extend(part.pages);
        sizes.extend(part.sizes);
        titles.extend(part.titles);
    }
    let sheets = Sheets {
        name: &prj.info.name,
        sizes,
        ids: page_ids(prj, &shows),
        paper: options.paper,
        titles,
        nodes,
        zoom: options.zoom,
        documents: options.documents,
        shows: &shows,
        // The document through `with_graphics`: an export of the whole project. Only document
        // pages carry one, so no other page loads its drawn fields for it.
        attached: &|k, put| {
            let Some(i) = shows[k] else { return };
            let pg = &prj.pages[i];
            if pg.kind == PageKind::Document {
                pg.with_graphics(|g| {
                    if let Some(doc) = g.document() {
                        if let Ok(bytes) = doc.bytes() {
                            put((&doc.name, doc.mime()), &bytes, &openecraft_core::frame::of_page(prj, i));
                        }
                    }
                });
            }
        },
    };
    assemble(pages, sheets, options.pdfa, options.layers)
}

/// A page of a PDF that is no page of a project.
pub struct Drawing<'a> {
    /// Its bookmark.
    pub title: String,
    /// Width and height, mm.
    pub size: (f32, f32),
    pub draw: &'a dyn Fn(&mut dyn Draw),
}

/// A PDF named `name` of free drawings, a page each, with a bookmark per page.
pub fn drawings(name: &str, pages: &[Drawing]) -> String {
    let drawn: Vec<PdfDraw> = pages
        .iter()
        .map(|page| {
            let mut d = PdfDraw { h: page.size.1, ..Default::default() };
            (page.draw)(&mut d);
            d.leave();
            d
        })
        .collect();
    let sheets = Sheets {
        name,
        sizes: pages.iter().map(|p| p.size).collect(),
        ids: vec![None; pages.len()],
        paper: None,
        titles: pages.iter().map(|p| p.title.clone()).collect(),
        nodes: (0..pages.len()).map(Outline::Page).collect(),
        zoom: LinkZoom::Keep,
        documents: &[],
        shows: &vec![None; pages.len()],
        attached: &|_, _| {},
    };
    assemble(drawn, sheets, false, false)
}

/// Takes the file a page carries: its name and type, its bytes and the frame of the page.
type Attach<'a> = &'a mut dyn FnMut((&str, &str), &[u8], &openecraft_core::frame::PlotFrame);

/// What a document is made of beside what its pages draw.
struct Sheets<'a> {
    /// Title of the document.
    name: &'a str,
    /// Width and height of the pages, mm.
    sizes: Vec<(f32, f32)>,
    /// The id of the page of the project each shows ([`PAGE_KEY`]).
    ids: Vec<Option<u64>>,
    /// The paper the pages are scaled to.
    paper: Option<OnPaper>,
    /// The bookmark of each page.
    titles: Vec<String>,
    nodes: Vec<Outline>,
    zoom: LinkZoom,
    /// The collected files beside the document ([`Options::documents`]).
    documents: &'a [(String, String)],
    /// The page of the project each page shows: a file it carries is written once.
    shows: &'a [Option<usize>],
    /// Hands over the file page `k` carries.
    attached: &'a dyn Fn(usize, Attach),
}

/// The document of the drawn `pages`.
fn assemble(pages: Vec<PdfDraw>, sheets: Sheets, pdfa: bool, layers: bool) -> String {
    let Sheets { name, sizes, ids, paper, titles, nodes, zoom, documents, shows, attached } = sheets;
    let fits: Vec<Fit> = sizes.iter().map(|&(w, h)| paper.map_or(Fit { size: (w * K, h * K), scale: 1.0, left: 0.0, bottom: 0.0 }, |paper| paper.fit((w, h)))).collect();
    // Object numbers: 1 catalog, 2 page tree, 3 font (PDF/A: the metadata), 4 outline root, 5 info, then
    // per page: page, content, bookmark; then the link annotations.
    let n = pages.len();
    let page_obj = |i: usize| 6 + 3 * i;
    // A link of page `k` on its sheet; scaled, it is cut at the drawing as the drawing itself is.
    let link_area = |k: usize, r: &[f32; 4]| {
        if paper.is_none() {
            return Some(*r);
        }
        let (w, h) = (sizes[k].0 * K, sizes[k].1 * K);
        let cut = [r[0].max(0.0), r[1].max(0.0), r[2].min(w), r[3].min(h)];
        (cut[0] < cut[2] && cut[1] < cut[3]).then(|| fits[k].rect(cut))
    };
    let mut next = 6 + 3 * n;
    // Bytes above 127 after the header mark the file as binary (PDF/A).
    let header = if pdfa { "%PDF-1.7\n%\u{e2}\u{e3}\u{cf}\u{d3}\n" } else if layers { "%PDF-1.5\n" } else { "%PDF-1.4\n" };
    let mut w = Writer { out: String::from(header), offsets: vec![0] };
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", page_obj(i))).collect();
    w.obj(2, &format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")));
    if pdfa {
        w.obj(3, &xmp(name));
    } else {
        w.obj(3, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
    }
    // The embedded font (F5) with the glyphs all pages use.
    let glyphs: BTreeMap<u16, char> = pages.iter().flat_map(|d| d.glyphs.iter().map(|(g, c)| (*g, *c))).collect();
    let unicode = embed_font(&mut w, &mut next, unicode_font(), &glyphs, "OECUBU+Ubuntu-Light");
    // The fallback fonts (F6 …) for glyphs the bundled font lacks.
    let fallback_refs = embed_fallback_fonts(&mut w, &mut next, &pages);
    // Bold, italic and bold italic texts (F2 … F4).
    // PDF/A has no standard fonts: every text is set in the embedded one.
    let mut standard_fonts = String::new();
    if !pdfa {
        let fonts = [next, next + 1, next + 2];
        next += 3;
        for (k, name) in ["Helvetica-Bold", "Helvetica-Oblique", "Helvetica-BoldOblique"].into_iter().enumerate() {
            w.obj(fonts[k], &format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>"));
        }
        standard_fonts = format!(" /F1 3 0 R /F2 {} 0 R /F3 {} 0 R /F4 {} 0 R", fonts[0], fonts[1], fonts[2]);
        let mono = [next, next + 1, next + 2, next + 3];
        next += 4;
        for (k, name) in ["Courier", "Courier-Bold", "Courier-Oblique", "Courier-BoldOblique"].into_iter().enumerate() {
            w.obj(mono[k], &format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>"));
        }
        let _ = write!(standard_fonts, " /FM1 {} 0 R /FM2 {} 0 R /FM3 {} 0 R /FM4 {} 0 R", mono[0], mono[1], mono[2], mono[3]);
    }
    let (ocg, layer_names) = write_layers(&mut w, &mut next, &pages);
    let (first, last, count) = write_outline(&mut w, &mut next, &nodes, 4, &titles, &page_obj);
    if n > 0 {
        w.obj(4, &format!("<< /Type /Outlines /First {first} 0 R /Last {last} 0 R /Count {count} >>"));
    } else {
        w.obj(4, "<< /Type /Outlines /Count 0 >>");
    }
    w.obj(5, &format!("<< /Title {} /Producer (OpenECraft) >>", text_string(name)));
    let mut attachments = Vec::new();
    let mut files = Vec::new();
    // The specifications of the files already written, by the page of the project.
    let mut specs: BTreeMap<Option<usize>, usize> = BTreeMap::new();
    // Annotations of PDF/A are printed.
    let flags = if pdfa { " /F 4" } else { "" };
    // The image objects already written, so that a logo of the title block is written once.
    let mut images: std::collections::HashMap<&PdfImage, usize> = std::collections::HashMap::new();
    let mut forms: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
    for (k, d) in pages.iter().enumerate() {
        let fit = &fits[k];
        let (width, height) = fit.size;
        let mut annots = Vec::new();
        attached(k, &mut |file, bytes, frame| {
            let spec = *specs.entry(shows[k]).or_insert_with(|| {
                let (name, spec) = write_file(&mut w, &mut next, file, bytes, pdfa);
                attachments.push(format!("{name} {spec} 0 R"));
                files.push(format!("{spec} 0 R"));
                spec
            });
            let annot = write_attachment(&mut w, &mut next, file.0, spec, frame, fit, pdfa);
            annots.push(format!("{annot} 0 R"));
        });
        for (rect, target, at) in &d.links {
            // On the page itself only to another place there.
            let Some(target) = Some(*target).filter(|t| (*t != k || at.is_some()) && *t < n) else { continue };
            let Some(rect) = link_area(k, rect) else { continue };
            // A point of the page in the upper left corner of the window, some room around it.
            let view = match at {
                Some(at) if zoom != LinkZoom::Page => {
                    let (left, top) = fits[target].point(x((at.x - LINK_ROOM).max(0.0)), (sizes[target].1 - (at.y - LINK_ROOM).max(0.0)) * K);
                    // On a scaled sheet the drawing keeps the size asked for.
                    let factor = if let LinkZoom::Factor(f) = zoom { format!("{:.4}", f / fits[target].scale) } else { "null".to_string() };
                    format!("/XYZ {left:.2} {top:.2} {factor}")
                }
                _ => "/Fit".to_string(),
            };
            let body = format!(
                "<< /Type /Annot /Subtype /Link /Rect [{:.2} {:.2} {:.2} {:.2}] /Border [0 0 0]{flags} /Dest [{} 0 R {view}] >>",
                rect[0], rect[1], rect[2], rect[3], page_obj(target)
            );
            w.obj(next, &body);
            annots.push(format!("{next} 0 R"));
            next += 1;
        }
        for (rect, url) in &d.urls {
            let Some(rect) = link_area(k, rect) else { continue };
            let body = format!(
                "<< /Type /Annot /Subtype /Link /Rect [{:.2} {:.2} {:.2} {:.2}] /Border [0 0 0]{flags} /A << /S /URI /URI ({}) >> >>",
                rect[0],
                rect[1],
                rect[2],
                rect[3],
                pdf_string(url)
            );
            w.obj(next, &body);
            annots.push(format!("{next} 0 R"));
            next += 1;
        }
        for (rect, name) in &d.documents {
            let (Some(rect), Some((_, path))) = (link_area(k, rect), documents.iter().find(|(n, _)| n == name)) else { continue };
            let body = format!(
                "<< /Type /Annot /Subtype /Link /Rect [{:.2} {:.2} {:.2} {:.2}] /Border [0 0 0]{flags} /A {} >>",
                rect[0], rect[1], rect[2], rect[3], open_file(path)
            );
            w.obj(next, &body);
            annots.push(format!("{next} 0 R"));
            next += 1;
        }
        let mut xobjects = Vec::new();
        for (k, img) in d.images.iter().enumerate() {
            let obj = *images.entry(img).or_insert_with(|| {
                let mask = if let Some(mask) = &img.mask {
                    w.obj(next, &format!("<< /Type /XObject /Subtype /Image {} /Length {} >>\nstream\n{}\nendstream", mask.dict, mask.data.len(), mask.data));
                    let reference = format!(" /SMask {next} 0 R");
                    next += 1;
                    reference
                } else { String::new() };
                w.obj(
                    next,
                    &format!("<< /Type /XObject /Subtype /Image {}{} /Length {} >>\nstream\n{}\nendstream", img.dict, mask, img.data.len(), img.data),
                );
                next += 1;
                next - 1
            });
            xobjects.push(format!("/Im{k} {obj} 0 R"));
        }
        for (k, (key, b, ops)) in d.shapes.iter().enumerate() {
            let obj = *forms.entry(*key).or_insert_with(|| {
                let ops = ascii85(&miniz_oxide::deflate::compress_to_vec_zlib(ops.as_bytes(), 6));
                let bounds = format!("{:.2} {:.2} {:.2} {:.2}", b[0], b[1], b[2], b[3]);
                w.obj(next, &format!("<< /Type /XObject /Subtype /Form /BBox [{bounds}] /Resources << >> /Length {} /Filter [/ASCII85Decode /FlateDecode] >>\nstream\n{ops}\nendstream", ops.len()));
                next += 1;
                next - 1
            });
            xobjects.push(format!("/V{k} {obj} 0 R"));
        }
        let xobject = if xobjects.is_empty() { String::new() } else { format!(" /XObject << {} >>", xobjects.join(" ")) };
        let po = page_obj(k);
        let properties = if d.used.is_empty() {
            String::new()
        } else {
            let list: Vec<String> = d.used.iter().enumerate().map(|(l, n)| format!("/L{l} {} 0 R", ocg + layer_names.iter().position(|x| *x == n).unwrap_or(0))).collect();
            format!(" /Properties << {} >>", list.join(" "))
        };
        let (dw, dh) = (sizes[k].0 * K, sizes[k].1 * K);
        let fitted = if paper.is_some() { format!(" /{FIT_KEY} [{:.6} {:.2} {:.2} {dh:.2}]", fit.scale, fit.left, fit.bottom) } else { String::new() };
        let shown = ids[k].map(|id| format!(" /{PAGE_KEY} ({id})")).unwrap_or_default();
        w.obj(
            po,
            &format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width:.2} {height:.2}]{fitted}{shown} /Resources << /Font << {standard_fonts}{}{fallback_refs} >>{xobject}{properties} >> /Contents {} 0 R /Annots [{}] >>",
                unicode.map(|u| format!(" /F5 {u} 0 R")).unwrap_or_default(),
                po + 1,
                annots.join(" ")
            ),
        );
        // Scaled, what the drawing has beyond its sheet would lie on the margin.
        let scaled = paper.map(|_| format!("q {:.6} 0 0 {:.6} {:.2} {:.2} cm 0 0 {dw:.2} {dh:.2} re W n\n{}Q\n", fit.scale, fit.scale, fit.left, fit.bottom, d.ops));
        let ops = ascii85(&miniz_oxide::deflate::compress_to_vec_zlib(scaled.as_ref().unwrap_or(&d.ops).as_bytes(), 6));
        w.obj(po + 1, &format!("<< /Length {} /Filter [/ASCII85Decode /FlateDecode] >>\nstream\n{ops}\nendstream", ops.len()));
    }
    let names = if attachments.is_empty() { String::new() } else { format!(" /Names << /EmbeddedFiles << /Names [{}] >> >>", attachments.join(" ")) };
    finish(w, next, pdfa, &names, (ocg, &layer_names), &files)
}

#[cfg(any(test, feature = "test-support"))]
pub mod decoded;

#[cfg(test)]
mod tests;
