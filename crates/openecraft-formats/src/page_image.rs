//! Pages as pictures (PNG, JPG, BMP, GIF, TIFF): the SVG of a page drawn on white with the bundled fonts, so
//! that a picture shows what the SVG export and the print show, on every machine alike.

use crate::page_files;
use openecraft_core::analysis::Analysis;
use openecraft_core::model::Project;
use openecraft_core::plotstyle::OutputMode;
use openecraft_core::svg;
use openecraft_i18n::{tr, tr_fmt};
use resvg::{tiny_skia, usvg};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Cursor;
use std::ops::RangeInclusive;
use std::sync::{Arc, OnceLock};

/// Pixels a picture can be wide: an A3 page of the widest is drawn in 280 MB.
pub const WIDTHS: RangeInclusive<i64> = 100..=10_000;
pub const DEFAULT_WIDTH: i64 = 2_000;
/// Pixels a picture can have: 600 MB to draw it in; every sheet of the A series fits at the
/// widest, a tall custom sheet needs a smaller width.
pub const MAX_PIXELS: u64 = 150_000_000;
pub const QUALITIES: RangeInclusive<i64> = 1..=100;
const DEFAULT_QUALITY: u8 = 90;

/// The file type of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpg,
    Bmp,
    Gif,
    Tiff,
}

impl Format {
    pub const ALL: [Format; 5] = [Format::Png, Format::Jpg, Format::Bmp, Format::Gif, Format::Tiff];
    pub const KEYS: [&'static str; 5] = [Format::Png.key(), Format::Jpg.key(), Format::Bmp.key(), Format::Gif.key(), Format::Tiff.key()];

    /// The name of the export and the extension of the file.
    pub const fn key(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpg => "jpg",
            Format::Bmp => "bmp",
            Format::Gif => "gif",
            Format::Tiff => "tiff",
        }
    }

    pub fn from_key(key: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|f| f.key().eq_ignore_ascii_case(key.trim()))
    }

    /// Pixels a side can have: JPG and GIF count them in 16 bits.
    fn max_side(self) -> u32 {
        match self {
            Format::Jpg | Format::Gif => u16::MAX.into(),
            Format::Png | Format::Bmp | Format::Tiff => u32::MAX,
        }
    }
}

/// What the pixels of a picture hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Depth {
    /// Red, green and blue; in a GIF its 256 colours.
    Colour,
    Grey,
    /// Black or white.
    Bit,
}

impl Depth {
    /// Bytes of a row of pixels.
    fn stride(self, width: u32) -> usize {
        match self {
            Depth::Colour => width as usize * 3,
            Depth::Grey => width as usize,
            Depth::Bit => width.div_ceil(8) as usize,
        }
    }
}

/// How pages become pictures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    format: Format,
    width: u32,
    mode: OutputMode,
    depth: Depth,
    quality: u8,
}

impl Style {
    /// Pictures of a type, `width` pixels wide; `bits` is the colour depth (24, 8 for grey, 1
    /// for black and white; none: the colours of the type), `quality` that of a JPG.
    pub fn new(format: Format, width: i64, mode: OutputMode, bits: Option<i64>, quality: Option<i64>) -> Result<Style, String> {
        if !WIDTHS.contains(&width) {
            return Err(tr_fmt!("A picture is {} to {} pixels wide, not {}", WIDTHS.start(), WIDTHS.end(), width));
        }
        let name = format.key().to_uppercase();
        let depth = match (bits, format) {
            (None, _) => Depth::Colour,
            (Some(24), Format::Png | Format::Jpg | Format::Bmp | Format::Tiff) => Depth::Colour,
            (Some(8), _) => Depth::Grey,
            (Some(1), Format::Png | Format::Bmp | Format::Gif | Format::Tiff) => Depth::Bit,
            (Some(bits), _) => return Err(tr_fmt!("A {} picture has no colour depth of {} bit", name, bits)),
        };
        let quality = match quality {
            None => DEFAULT_QUALITY,
            Some(_) if format != Format::Jpg => return Err(tr_fmt!("A {} picture has no quality: only JPG has one", name)),
            Some(q) if QUALITIES.contains(&q) => q as u8,
            Some(q) => return Err(tr_fmt!("The quality of a JPG picture is {} to {}, not {}", QUALITIES.start(), QUALITIES.end(), q)),
        };
        // One bit has no colours and no grey: drawn as the output mode black and white.
        let mode = if depth == Depth::Bit { OutputMode::BlackWhite } else { mode };
        Ok(Style { format, width: width as u32, mode, depth, quality })
    }
}

/// The fonts of the editor and none of the machine.
fn fonts() -> Arc<usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut db = usvg::fontdb::Database::new();
            let mut load = |data: &[u8]| {
                let ids = db.load_font_source(usvg::fontdb::Source::Binary(Arc::new(data.to_vec())));
                ids.first().and_then(|id| db.face(*id)).and_then(|face| face.families.first()).map(|(name, _)| name.clone()).unwrap_or_default()
            };
            let (sans, mono) = (load(epaint_default_fonts::UBUNTU_LIGHT), load(epaint_default_fonts::HACK_REGULAR));
            load(epaint_default_fonts::NOTO_EMOJI_REGULAR);
            load(epaint_default_fonts::EMOJI_ICON);
            for font in &openecraft_fonts::CJK {
                load(font.data);
            }
            db.set_sans_serif_family(sans.clone());
            db.set_serif_family(sans);
            db.set_monospace_family(mono);
            Arc::new(db)
        })
        .clone()
}

/// The SVG of a page read with the fonts of the editor.
fn tree_of(drawing: &str) -> Result<usvg::Tree, String> {
    let fonts = fonts();
    let family = fonts.family_name(&usvg::fontdb::Family::SansSerif).to_string();
    let options = usvg::Options { fontdb: fonts, font_family: family, ..Default::default() };
    usvg::Tree::from_str(drawing, &options).map_err(|e| e.to_string())
}

/// The height of a picture `width` pixels wide.
fn height_of(tree: &usvg::Tree, width: u32) -> u32 {
    ((tree.size().height() * width as f32 / tree.size().width()).round() as u32).max(1)
}

/// The page on white.
fn painted(tree: &usvg::Tree, width: u32, height: u32) -> Result<tiny_skia::Pixmap, String> {
    let scale = width as f32 / tree.size().width();
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or_else(|| tr("The picture is too large").to_string())?;
    pixmap.fill(tiny_skia::Color::WHITE);
    resvg::render(tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Ok(pixmap)
}

/// A small picture of a page ([`thumbnail`]).
pub struct Thumbnail {
    /// The number of what the page draws: the same while its picture is the same.
    pub drawing: u64,
    /// Width and height in pixels.
    pub size: [usize; 2],
    /// Four bytes a pixel, opaque.
    pub rgba: Vec<u8>,
}

/// The page as a small picture `width` pixels wide, its lines at least a pixel thick; none when it still draws `known`.
pub fn thumbnail(prj: &Project, an: &Analysis, page: usize, width: u32, known: Option<u64>) -> Result<Option<Thumbnail>, String> {
    let svg = svg::page_svg_pixels(prj, an, page, OutputMode::Colour, width);
    let mut hasher = DefaultHasher::new();
    svg.hash(&mut hasher);
    let drawing = hasher.finish();
    if known == Some(drawing) {
        return Ok(None);
    }
    let tree = tree_of(&svg)?;
    let height = height_of(&tree, width);
    let rgba = painted(&tree, width, height)?.take();
    Ok(Some(Thumbnail { drawing, size: [width as usize, height as usize], rgba }))
}

/// The page as a picture, in the proportions of its sheet.
pub fn picture(prj: &Project, an: &Analysis, page: usize, style: Style) -> Result<Vec<u8>, String> {
    let Style { format, width, mode, depth, .. } = style;
    let drawing = match depth {
        Depth::Bit => svg::page_svg_pixels(prj, an, page, mode, width),
        Depth::Colour | Depth::Grey => svg::page_svg_mode(prj, an, page, mode),
    };
    let tree = tree_of(&drawing)?;
    let height = height_of(&tree, width);
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(tr_fmt!("A picture of {} x {} pixels is too large (at most {} million pixels): choose a smaller width", width, height, MAX_PIXELS / 1_000_000));
    }
    if width.max(height) > format.max_side() {
        return Err(tr_fmt!("A {} picture has at most {} pixels a side, not {}: choose a smaller width or another file type", format.key().to_uppercase(), format.max_side(), width.max(height)));
    }
    let mut pixmap = painted(&tree, width, height)?;
    let data = pixmap.data_mut();
    match format {
        Format::Gif => gif(width, height, depth, data),
        Format::Bmp => Ok(bmp(width, height, depth, rows(data, width, height, depth))),
        Format::Png => png(width, height, depth, rows(data, width, height, depth)),
        Format::Tiff => tiff(width, height, depth, rows(data, width, height, depth)).map_err(|e| e.to_string()),
        Format::Jpg => {
            let colours = if depth == Depth::Colour { ::image::ExtendedColorType::Rgb8 } else { ::image::ExtendedColorType::L8 };
            let mut out = Vec::new();
            let mut encoder = ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, style.quality);
            encoder.encode(rows(data, width, height, depth), width, height, colours).map_err(|e| e.to_string())?;
            Ok(out)
        }
    }
}

fn rgb(data: &[u8], pixel: usize) -> [u8; 3] {
    [data[pixel * 4], data[pixel * 4 + 1], data[pixel * 4 + 2]]
}

fn grey([r, g, b]: [u8; 3]) -> u8 {
    ((u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 + 500) / 1000) as u8
}

/// Whether a pixel is white in one bit: a quarter covered by black is black, so that a line one
/// pixel wide between two rows of pixels stays.
fn white(pixel: [u8; 3]) -> bool {
    grey(pixel) >= 192
}

/// The rows of pixels as the files hold them, made of the four bytes per pixel of `data` in
/// their place instead of in a second buffer.
fn rows(data: &mut [u8], width: u32, height: u32, depth: Depth) -> &[u8] {
    let (columns, lines) = (width as usize, height as usize);
    match depth {
        Depth::Colour => {
            for i in 0..columns * lines {
                data.copy_within(i * 4..i * 4 + 3, i * 3);
            }
        }
        Depth::Grey => {
            for i in 0..columns * lines {
                data[i] = grey(rgb(data, i));
            }
        }
        Depth::Bit => {
            let stride = depth.stride(width);
            for (y, x) in (0..lines).flat_map(|y| (0..columns).step_by(8).map(move |x| (y, x))) {
                let bits = (x..columns.min(x + 8)).filter(|&i| white(rgb(data, y * columns + i))).fold(0, |bits, i| bits | 0x80 >> (i - x));
                data[y * stride + x / 8] = bits;
            }
        }
    }
    &data[..depth.stride(width) * lines]
}

fn png(width: u32, height: u32, depth: Depth, rows: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut out, width, height);
    encoder.set_color(if depth == Depth::Colour { ::png::ColorType::Rgb } else { ::png::ColorType::Grayscale });
    encoder.set_depth(if depth == Depth::Bit { ::png::BitDepth::One } else { ::png::BitDepth::Eight });
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rows).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// A Windows bitmap; the encoder of the `image` crate has no 1 bit.
fn bmp(width: u32, height: u32, depth: Depth, rows: &[u8]) -> Vec<u8> {
    let stride = depth.stride(width);
    let padding = stride.next_multiple_of(4) - stride;
    let (bits, colours): (u16, u32) = match depth {
        Depth::Colour => (24, 0),
        Depth::Grey => (8, 256),
        Depth::Bit => (1, 2),
    };
    let (start, size) = (54 + colours * 4, (stride + padding) as u32 * height);
    let mut out = Vec::with_capacity((start + size) as usize);
    out.extend(b"BM");
    out.extend([start + size, 0, start, 40, width, height].iter().flat_map(|v| v.to_le_bytes()));
    out.extend([1, bits].iter().flat_map(|v| v.to_le_bytes()));
    out.extend([0, size, 0, 0, colours, 0].iter().flat_map(|v| v.to_le_bytes()));
    for i in 0..colours {
        let level = (i * 255 / (colours - 1)) as u8;
        out.extend([level, level, level, 0]);
    }
    // From the lowest row up, blue before green before red.
    for row in rows.chunks_exact(stride).rev() {
        if depth == Depth::Colour {
            out.extend(row.as_chunks::<3>().0.iter().flat_map(|[r, g, b]| [b, g, r]));
        } else {
            out.extend(row);
        }
        out.extend(&[0; 3][..padding]);
    }
    out
}

/// A TIFF file packed with LZW, which every reader knows.
fn tiff(width: u32, height: u32, depth: Depth, rows: &[u8]) -> ::tiff::TiffResult<Vec<u8>> {
    use ::tiff::encoder::{colortype, Compression, TiffEncoder};
    let mut out = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut out)?.with_compression(Compression::Lzw);
    match depth {
        Depth::Colour => encoder.write_image::<colortype::RGB8>(width, height, rows)?,
        Depth::Grey => encoder.write_image::<colortype::Gray8>(width, height, rows)?,
        Depth::Bit => {
            // The encoder counts bytes; the file says the pixels.
            let mut image = encoder.new_image::<Bits>(depth.stride(width) as u32, height)?;
            image.encoder().write_tag(::tiff::tags::Tag::ImageWidth, width)?;
            image.write_data(rows)?;
        }
    }
    Ok(out.into_inner())
}

/// Eight pixels of one bit a byte, which the `tiff` crate has no colour type for.
struct Bits;

impl ::tiff::encoder::colortype::ColorType for Bits {
    type Inner = u8;
    const TIFF_VALUE: ::tiff::tags::PhotometricInterpretation = ::tiff::tags::PhotometricInterpretation::BlackIsZero;
    const BITS_PER_SAMPLE: &'static [u16] = &[1];
    const SAMPLE_FORMAT: &'static [::tiff::tags::SampleFormat] = &[::tiff::tags::SampleFormat::Uint];

    /// Written without a predictor: bits have none.
    fn horizontal_predict(row: &[u8], result: &mut Vec<u8>) {
        result.extend(row);
    }
}

/// A GIF file: a byte per pixel, the place of its colour in the palette.
fn gif(width: u32, height: u32, depth: Depth, data: &mut [u8]) -> Result<Vec<u8>, String> {
    let pixels = width as usize * height as usize;
    let palette: Vec<u8> = match depth {
        Depth::Colour => {
            let (palette, places) = palette(data);
            for i in 0..pixels {
                data[i] = places[index(rgb(data, i))] as u8;
            }
            palette.concat()
        }
        Depth::Grey => {
            rows(data, width, height, depth);
            (0..=255).flat_map(|level| [level; 3]).collect()
        }
        Depth::Bit => {
            for i in 0..pixels {
                data[i] = white(rgb(data, i)).into();
            }
            vec![0, 0, 0, 255, 255, 255]
        }
    };
    let side = |pixels: u32| u16::try_from(pixels).map_err(|e| e.to_string());
    let (width, height) = (side(width)?, side(height)?);
    let mut encoder = ::gif::Encoder::new(Vec::new(), width, height, &palette).map_err(|e| e.to_string())?;
    let frame = ::gif::Frame { width, height, buffer: data[..pixels].into(), ..Default::default() };
    encoder.write_frame(&frame).map_err(|e| e.to_string())?;
    encoder.into_inner().map_err(|e| e.to_string())
}

fn index([r, g, b]: [u8; 3]) -> usize {
    usize::from(r) << 16 | usize::from(g) << 8 | usize::from(b)
}

/// At most 256 colours for the pixels of `data` and the place of every colour of these
/// ([`index`]) among them. All colours if they are no more, else the most frequent ones as they
/// are and none nearer to another than needed, so that paper, lines and texts keep theirs.
fn palette(data: &[u8]) -> (Vec<[u8; 3]>, Vec<u32>) {
    let mut table = vec![0u32; 1 << 24];
    for &[r, g, b, _] in data.as_chunks::<4>().0 {
        table[index([r, g, b])] += 1;
    }
    let mut colours: Vec<(u32, [u8; 3])> = table.iter().enumerate().filter(|(_, n)| **n > 0).map(|(i, n)| (*n, [(i >> 16) as u8, (i >> 8) as u8, i as u8])).collect();
    colours.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    let distance = |a: [u8; 3], b: [u8; 3]| (0..3).map(|i| u32::from(a[i].abs_diff(b[i])).pow(2)).sum::<u32>();
    let mut near = 0;
    let palette = loop {
        let mut palette: Vec<[u8; 3]> = Vec::with_capacity(256);
        let all = colours.iter().all(|&(_, c)| {
            let new = palette.iter().all(|&p| distance(p, c) > near);
            if new && palette.len() < 256 {
                palette.push(c);
                return true;
            }
            !new
        });
        if all {
            break palette;
        }
        near = near * 2 + 1;
    };
    for &(_, c) in &colours {
        table[index(c)] = (0..palette.len() as u32).min_by_key(|&i| distance(palette[i as usize], c)).unwrap_or_default();
    }
    (palette, table)
}

/// The pages as a ZIP archive with a picture each.
pub fn pictures_zip(prj: &Project, an: &Analysis, pages: &[usize], style: Style, naming: page_files::Naming) -> Result<Vec<u8>, String> {
    page_files::zip(prj, pages, style.format.key(), naming, |page| picture(prj, an, page, style))
}

#[cfg(test)]
mod tests;
