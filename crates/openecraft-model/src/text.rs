//! Free texts: the lines of a text (wrapped at its width), the anchor point of each
//! line with the text's rotation and alignment, the area a text covers, and path
//! function texts (the function text of the functions in the same column of a page
//! that have none of their own).

use crate::geom::{p, P, R};
use crate::model::{Page, Project, SymbolInst, TextItem, VAnchor};
use crate::symbols::{Anchor, Func};
use crate::text_height::EM;
use openecraft_i18n::tr;
use std::borrow::Cow;

/// Line pitch in text heights (about one em of the reference font).
pub const LINE: f32 = 1.4;
/// Estimated width of a letter in text heights: about half an em of the reference font.
pub const LETTER: f32 = 0.496 * EM;

/// Estimated width of a text (the canvas, the exports and the hit tests share it): a letter
/// about half an em of the reference font.
pub fn est_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * LETTER
}

/// Glyph widths of Helvetica (1/1000 em) for ASCII 32..=126.
pub const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556,
    278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667,
    611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833,
    556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// Glyph widths of Helvetica-Bold (1/1000 em) for ASCII 32..=126.
const HELVETICA_BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556,
    333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667,
    611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889,
    611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

/// Width of a text as the PDF and SVG exports draw it: Helvetica (Helvetica-Bold for a
/// bold text) at the em size of the text ([`EM`] times the size), letters beyond ASCII as wide as the PDF export
/// reckons them (the bundled fonts of other scripts one em).
pub fn drawn_width(text: &str, size: f32, bold: bool) -> f32 {
    text.chars().map(|c| letter_width(c, bold)).sum::<f32>() * size * EM / 1000.
}

/// Width of a letter as [`drawn_width`] counts it, in 1/1000 em.
fn letter_width(c: char, bold: bool) -> f32 {
    let widths = if bold { &HELVETICA_BOLD } else { &HELVETICA };
    match c {
        ' '..='~' => widths[c as usize - 32] as f32,
        c if (c as u32) < 0x2E80 => 556.,
        _ => 1000.,
    }
}

/// [`drawn_width`] of `text` up to each of the byte positions `ends` (rising), in one pass over the text.
pub fn drawn_widths(text: &str, ends: &[usize], size: f32, bold: bool) -> Vec<f32> {
    sums_to(text, ends, |c| letter_width(c, bold)).into_iter().map(|w| w * size * EM / 1000.).collect()
}

/// The sum of the widths `width` of the letters of `text` up to each of the byte positions `ends` (rising): added up
/// from the start as for each part alone, so that the sums are the same to the bit.
pub fn sums_to(text: &str, ends: &[usize], width: impl Fn(char) -> f32) -> Vec<f32> {
    let mut letters = text.char_indices().peekable();
    let mut sum = 0.0;
    ends.iter()
        .map(|&end| {
            while let Some((_, c)) = letters.next_if(|&(at, _)| at < end) {
                sum += width(c);
            }
            sum
        })
        .collect()
}

/// Conservative annotation width at the em size of the text. Wide ASCII glyphs
/// use the PDF metrics; narrow glyphs retain the canvas estimate and other scripts
/// reserve one em per character.
pub fn annotation_width(text: &str, size: f32) -> f32 {
    text.chars().map(|c| match c {
        ' '..='~' => HELVETICA[c as usize - 32].max(620) as f32,
        _ => 1000.,
    }).sum::<f32>() * size * EM / 1000.
}

/// How a text is drawn: height, anchors, rotation and style.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub h: Anchor,
    pub v: VAnchor,
    /// Degrees, counter-clockwise.
    pub angle: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// Width of the letters to their usual width.
    pub width: f32,
    pub font: crate::model::PropFont,
}

impl TextStyle {
    pub fn plain(size: f32, h: Anchor, v: VAnchor) -> TextStyle {
        TextStyle { size, h, v, angle: 0.0, bold: false, italic: false, underline: false, width: 1.0, font: crate::model::PropFont::Default }
    }

    /// The style of a text item; its lines are anchored at their middle.
    pub fn of(t: &TextItem) -> TextStyle {
        TextStyle { size: t.size, h: t.align, v: VAnchor::Middle, angle: t.angle, bold: t.bold, italic: t.italic, underline: t.underline, width: t.factor(), font: crate::model::PropFont::Default }
    }

    pub fn is_plain(&self) -> bool {
        self.angle == 0.0 && !self.bold && !self.italic && !self.underline && self.width == 1.0 && self.font == crate::model::PropFont::Default
    }
}

/// Rotates a vector by `angle` degrees counter-clockwise (page coordinates, y down).
pub fn rotate(v: P, angle: f32) -> P {
    if angle == 0.0 {
        return v;
    }
    let (s, c) = angle.to_radians().sin_cos();
    p(v.x * c + v.y * s, v.y * c - v.x * s)
}

/// The lines of a text: explicit line breaks are kept; lines wider than `width` mm
/// (if > 0) are wrapped at blanks, a single word wider than that stays on its line.
pub fn wrap(text: &str, size: f32, width: f32) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if width <= 0.0 || est_width(line, size) <= width {
            out.push(line.to_string());
            continue;
        }
        let mut cur = String::new();
        for word in line.split(' ') {
            let longer = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if cur.is_empty() || est_width(&longer, size) <= width {
                cur = longer;
            } else {
                out.push(std::mem::replace(&mut cur, word.to_string()));
            }
        }
        out.push(cur);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Offset of the first line's anchor from `pos` along the text's "down" direction
/// (before rotation): the block hangs from `pos`, is centred on it or ends at it.
fn first_line(t: &TextItem, n: usize) -> f32 {
    let span = n.saturating_sub(1) as f32 * LINE * t.size;
    match t.valign {
        VAnchor::Top => 0.0,
        VAnchor::Middle => -span / 2.0,
        VAnchor::Bottom => -span,
    }
}

/// The lines of a text as shown (`shown`: its text with the placeholders filled in)
/// with the anchor point of each line.
pub fn lines(t: &TextItem, shown: &str) -> Vec<(P, String)> {
    let ls = wrap(shown, t.size, t.width / t.factor());
    let y0 = first_line(t, ls.len());
    ls.into_iter().enumerate().map(|(i, l)| (t.pos + rotate(p(0.0, y0 + i as f32 * LINE * t.size), t.angle), l)).collect()
}

/// Corners of the area the text covers, rotated with the text, with a margin of
/// `pad` text heights (background and frame).
pub fn corners(t: &TextItem, shown: &str, pad: f32) -> [P; 4] {
    let ls = wrap(shown, t.size, t.width / t.factor());
    let w = ls.iter().map(|l| est_width(l, t.size) * t.factor()).fold(0.0, f32::max).max(t.size * LETTER);
    let (x0, x1) = match t.align {
        Anchor::Left => (0.0, w),
        Anchor::Center => (-w / 2.0, w / 2.0),
        Anchor::Right => (-w, 0.0),
    };
    let y0 = first_line(t, ls.len());
    let y1 = y0 + (ls.len() - 1) as f32 * LINE * t.size;
    let (m, n) = (t.size * (0.7 + pad), t.size * pad);
    [p(x0 - n, y0 - m), p(x1 + n, y0 - m), p(x1 + n, y1 + m), p(x0 - n, y1 + m)].map(|q| t.pos + rotate(q, t.angle))
}

/// Axis-aligned area of a text (picking, selection frames).
pub fn bounds(t: &TextItem, shown: &str) -> R {
    let mut r = R::nothing();
    for q in corners(t, shown, 0.0) {
        r.extend(q);
    }
    r
}

/// Where the number of the rung goes in the text of a ladder ([`TextItem::rungs`]).
pub const RUNG: &str = "{rung}";

/// The texts a free text draws, each with what it shows (`shown`: its text with the other
/// placeholders filled in): the text itself, or that of a ladder at each of its rungs on the page
/// named `page`, with the number of the rung in place of [`RUNG`], without that after the text.
pub fn rows<'a>(t: &'a TextItem, shown: String, page: &str) -> Vec<(Cow<'a, TextItem>, String)> {
    let Some(rungs) = t.rungs else { return vec![(Cow::Borrowed(t), shown)] };
    let numbered = |i: usize| {
        let number = rungs.label(page, i);
        let text = if shown.contains(RUNG) { shown.replace(RUNG, &number) } else { format!("{shown}{number}") };
        (Cow::Owned(TextItem { pos: t.pos + p(0.0, i as f32 * rungs.distance), ..t.clone() }), text)
    };
    (0..rungs.count()).map(numbered).collect()
}

/// Axis-aligned area of all [`rows`] of a text.
pub fn rows_bounds(t: &TextItem, shown: String, page: &str) -> R {
    let mut r = R::nothing();
    for (t, shown) in rows(t, shown, page) {
        r.union(bounds(&t, &shown));
    }
    r
}

/// Which path function text a function without one of its own takes (roadmap F02.13): a project setting, in general
/// ([`crate::settings::PATH_TEXT`]) and for kinds of functions ([`PathKind`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PathSearch {
    /// The first one in its column of the plot frame.
    #[default]
    Column,
    /// The first one in its column and row.
    Field,
    /// The nearest one above it in its column.
    Above,
    /// The nearest one below it in its column.
    Below,
    Off,
}

impl PathSearch {
    pub const ALL: [PathSearch; 5] = [PathSearch::Column, PathSearch::Field, PathSearch::Above, PathSearch::Below, PathSearch::Off];

    pub const fn key(self) -> &'static str {
        match self {
            PathSearch::Column => "column",
            PathSearch::Field => "field",
            PathSearch::Above => "above",
            PathSearch::Below => "below",
            PathSearch::Off => "off",
        }
    }

    pub const KEYS: [&'static str; Self::ALL.len()] = openecraft_base::enum_keys!(Self);

    pub fn from_key(key: &str) -> Option<PathSearch> {
        Self::ALL.into_iter().find(|s| s.key() == key.trim())
    }

    pub fn title(self) -> &'static str {
        match self {
            PathSearch::Column => tr("In the same column"),
            PathSearch::Field => tr("In the same column and row"),
            PathSearch::Above => tr("Nearest above in the column"),
            PathSearch::Below => tr("Nearest below in the column"),
            PathSearch::Off => tr("No path function text"),
        }
    }
}

/// The kinds of functions that can have a [`PathSearch`] of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKind {
    Contact,
    Terminal,
    Plug,
    Plc,
}

impl PathKind {
    pub const ALL: [PathKind; 4] = [PathKind::Contact, PathKind::Terminal, PathKind::Plug, PathKind::Plc];

    /// That of a placed function; none for main functions and the others, which follow the general setting.
    fn of(prj: &Project, s: &SymbolInst) -> Option<PathKind> {
        let def = prj.symbol(&s.sym)?;
        match s.func(&def) {
            Func::Aux(_) | Func::Auxiliary => Some(PathKind::Contact),
            Func::Terminal => Some(PathKind::Terminal),
            Func::Plug(_) => Some(PathKind::Plug),
            Func::Plc => Some(PathKind::Plc),
            _ => None,
        }
    }

    /// The setting of the kind.
    pub const fn setting(self) -> &'static str {
        match self {
            PathKind::Contact => crate::settings::PATH_TEXT_CONTACTS,
            PathKind::Terminal => crate::settings::PATH_TEXT_TERMINALS,
            PathKind::Plug => crate::settings::PATH_TEXT_PLUGS,
            PathKind::Plc => crate::settings::PATH_TEXT_PLC,
        }
    }
}

/// The path function text functions of `kind` take; none: those without a setting of their own.
fn path_search(prj: &Project, kind: Option<PathKind>) -> PathSearch {
    let set = |key: &str| PathSearch::from_key(&crate::settings::resolve(prj, key).0);
    kind.and_then(|k| set(k.setting())).or_else(|| set(crate::settings::PATH_TEXT)).unwrap_or_default()
}

/// The path function text at `pos` on a page that `search` finds: the first or nearest text with content.
pub fn path_text(prj: &Project, page_i: usize, pos: P, search: PathSearch) -> Option<&TextItem> {
    let page = prj.pages.get(page_i)?;
    if search == PathSearch::Off || !has_path_texts(page) {
        return None;
    }
    let frame = crate::frame::of_page(prj, page_i);
    let col = frame.column_index(pos);
    let mut found = page.texts.iter().filter(|t| t.path_function && !t.text.trim().is_empty() && frame.column_index(t.pos) == col);
    match search {
        PathSearch::Column | PathSearch::Off => found.next(),
        PathSearch::Field => {
            let row = frame.row_index(pos);
            found.find(|t| frame.row_index(t.pos) == row)
        }
        PathSearch::Above => found.filter(|t| t.pos.y <= pos.y).min_by(|a, b| b.pos.y.total_cmp(&a.pos.y)),
        PathSearch::Below => found.filter(|t| t.pos.y >= pos.y).min_by(|a, b| a.pos.y.total_cmp(&b.pos.y)),
    }
}

fn has_path_texts(page: &Page) -> bool {
    page.texts.iter().any(|t| t.path_function)
}

/// The path function text a function like `s` takes at `pos`, as the setting of its kind says.
pub fn path_text_of<'a>(prj: &'a Project, page_i: usize, s: &SymbolInst, pos: P) -> Option<&'a TextItem> {
    // Few pages have one: the settings are read only there.
    prj.pages.get(page_i).filter(|page| has_path_texts(page))?;
    path_text(prj, page_i, pos, path_search(prj, PathKind::of(prj, s)))
}

/// Function text of a placed function: its own, or the path function text of the
/// place it stands in ([`path_text_of`]; for a further placement those of its function).
pub fn function_text<'a>(prj: &'a Project, page_i: usize, s: &'a SymbolInst) -> &'a str {
    let (page_i, s) = prj.function_place(s).unwrap_or((page_i, s));
    if !s.function_text.is_empty() {
        return &s.function_text;
    }
    path_text_of(prj, page_i, s, s.pos).map(|t| t.text.as_str()).unwrap_or("")
}
