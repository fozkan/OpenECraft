//! A title block as a DXF drawing in mm: its lines, areas, texts and pictures as plain objects, its elements with all
//! their settings in the hidden field of the block [`TITLE_BLOCK`], whose insertion point is the top left corner of the
//! title block area. `openecraft-dxf` reads it back.

use super::*;
use crate::frame::TITLE_W;
use crate::geom::GRID;
use crate::model::forms::{FormItem, Show};

/// The block with the elements of a title block in its field [`ITEMS_FIELD`], as JSON.
pub const TITLE_BLOCK: &str = "OEC_TITLE_BLOCK";
const ITEMS_FIELD: &str = "ITEMS";
/// A text that starts with this inside a square is a QR code of the size of the square; its content follows.
pub const QR_MARK: &str = "QR:";
/// A text that starts with this inside a rectangle is a picture in place of the rectangle; the name of its file follows.
pub const IMAGE_MARK: &str = "IMAGE:";

/// Whether `name` (the text between the braces) is a placeholder of a form: one of the list, a property or a field.
fn is_placeholder(name: &str) -> bool {
    let known = || crate::model::forms::PLACEHOLDERS.iter().any(|(p, _)| p.trim_matches(['{', '}']) == name);
    let start = name.starts_with(|c: char| c.is_ascii_lowercase());
    start && name.chars().all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c)) && (name.contains(['.', ':']) || known())
}

/// `text` with the placeholders between `from` between `to`.
fn swapped(text: &str, from: (char, char), to: (char, char)) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find(from.0) {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        match rest.find(from.1).filter(|&end| is_placeholder(&rest[..end])) {
            Some(end) => {
                out.extend([to.0]);
                out.push_str(&rest[..end]);
                out.extend([to.1]);
                rest = &rest[end + 1..];
            }
            None => out.push(from.0),
        }
    }
    out + rest
}

/// A text as the drawing shows it: `<page.description>` for `{page.description}`.
pub fn shown_text(text: &str) -> String {
    if text.contains("{{") { text.to_string() } else { swapped(text, ('{', '}'), ('<', '>')) }
}

/// The text of a form for one of a drawing ([`shown_text`] back).
pub fn form_text(text: &str) -> String {
    swapped(text, ('<', '>'), ('{', '}'))
}

/// The PNG and JPEG pictures of `items` as files beside the drawing ([`symbol_pictures`]).
pub fn title_block_pictures(items: &[FormItem], stem: &str, taken: impl Fn(&str, &[u8]) -> bool) -> Vec<PictureFile> {
    let pictures = items.iter().enumerate().filter_map(|(i, item)| match item {
        FormItem::Image { picture: Some(picture), .. } => Some((i, &picture.file)),
        _ => None,
    });
    picture_files(pictures, stem, taken)
}

/// What the drawing of a title block shows of a page as a help, on locked layers that are not plotted and not read back.
#[derive(Clone, Copy)]
pub struct Guides<'a> {
    pub prj: &'a Project,
    pub page: usize,
    /// The sheet, its frame with the columns and rows, the area of the title block and beside them the list of the
    /// placeholders, on [`HELP_LAYER`].
    pub frame: bool,
    /// The points of the grid, on [`GRID_LAYER`].
    pub grid: bool,
}

/// Draws `guides` at the size the title block is drawn in.
fn draw_guides(d: &mut DxfDraw, guides: Guides) {
    let Guides { prj, page, .. } = guides;
    let frame = crate::frame::of_page(prj, page);
    let (o, k) = (frame.title_origin(), 1.0 / frame.title_scale());
    if guides.grid {
        // Only inside the frame; a finer grid would be too many points.
        let grid = prj.pages[page].own_grid().unwrap_or(GRID).max(GRID);
        grid_points(d, frame.border(), grid, |q| (q - o) * k);
    }
    if !guides.frame {
        return;
    }
    d.user_layers.insert(HELP_LAYER.to_string(), HELP_LAYER.to_string());
    d.layer(Some(HELP_LAYER));
    d.place = Some(Affine { x: p(k, 0.0), y: p(0.0, -k), at: p(-o.x * k, o.y * k) });
    d.rect(p(0.0, 0.0), p(frame.width(), frame.height()), 0.13, Ink::Frame, false);
    d.rect(o, o + p(TITLE_W, frame.title_height()) * (1.0 / k), 0.13, Ink::Frame, false);
    crate::render::draw_bare_frame(d, prj, page, &frame);
    d.place = None;
    // The texts to write for the placeholders, right of the sheet.
    let at = p((frame.width() - o.x) * k + 10.0, -o.y * k);
    let listed = crate::model::forms::PLACEHOLDERS.iter().filter(|(ph, _)| *ph != "{{ }}").map(|(ph, meaning)| (shown_text(ph), *meaning));
    let qr = (format!("{QR_MARK} <page.document>"), openecraft_i18n::tr_const!("Inside a square: a QR code with this content"));
    for (i, (written, meaning)) in listed.chain([qr]).enumerate() {
        let y = i as f32 * 5.0 + 2.5;
        d.text(at + p(0.0, y), &written, 2.5, Anchor::Left, VAnchor::Middle, Ink::FrameText);
        d.text(at + p(70.0, y), openecraft_i18n::tr(meaning), 2.5, Anchor::Left, VAnchor::Middle, Ink::FrameText);
    }
    d.layer(None);
}

/// The PNG or JPEG picture of the file `name` as `beside` gives its content.
pub fn picture_beside(name: &str, beside: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<crate::model::forms::Picture> {
    crate::graphics::picture(name, &beside(name)?)
}

/// A rectangle with `text` in it, for an element the drawing cannot show.
fn named_box(d: &mut DxfDraw, a: P, b: P, text: &str) {
    d.rect(a, b, 0.13, Ink::Frame, false);
    let width = text.lines().map(|l| crate::text::est_width(l, 1.0)).fold(1.0, f32::max);
    let size = ((b.x - a.x) * 0.9 / width).clamp(0.8, ((b.y - a.y) / 5.0).max(0.8));
    d.text((a + b) * 0.5, text, size, Anchor::Center, VAnchor::Middle, Ink::FrameText);
}

/// `items` as a DXF drawing with its pictures as IMAGE objects that name the files `pictures` (one without a file as a box with its name), and `guides`.
pub fn title_block_dxf(items: &[FormItem], pictures: &[PictureFile], guides: Option<Guides>) -> String {
    let layers: Vec<(&str, u8)> = LAYERS.iter().chain(&SYMBOL_LAYERS).chain(&[(HELP_LAYER, 8), (GRID_LAYER, 8)]).copied().collect();
    drawing_on(&layers, 0.0, |d| {
        d.exact_colours = true;
        if let Some(guides) = guides.filter(|g| g.page < g.prj.pages.len()) {
            draw_guides(d, guides);
        }
        for (i, item) in items.iter().enumerate() {
            match item {
                FormItem::Image { a, b, picture: Some(picture), .. } => {
                    let at = crate::graphics::fitted_image(picture, *a, *b);
                    if let Some(k) = pictures.iter().position(|f| f.prim == i) {
                        image_object(d, &pictures[k], k, &[at.a, p(at.b.x, at.a.y), at.b, p(at.a.x, at.b.y)]);
                    } else {
                        named_box(d, at.a, at.b, &format!("{IMAGE_MARK} {}", picture.file.name));
                    }
                }
                // The code of a placeholder says nothing: its place and content.
                FormItem::Qr { a, size, text, .. } => {
                    named_box(d, *a, *a + p(*size, *size), &format!("{QR_MARK} {}", shown_text(text)));
                }
                FormItem::Image { .. } => {}
                _ => {
                    let mut plain = item.clone();
                    *plain.show_mut() = Show::default();
                    if let FormItem::Text { max_width, .. } = &mut plain {
                        *max_width = 0.0;
                    }
                    crate::render::draw_form_item(d, &plain, &shown_text);
                }
            }
        }
        d.defs.push((TITLE_BLOCK.to_string(), attdef(ITEMS_FIELD, 0.0, FIELD_STEP)));
        // Compact JSON has blanks only in its texts. A DWG file loses those at the ends of a field.
        let json = serde_json::to_string(items).unwrap_or_default().replace(' ', "\\u0020");
        let _ = write!(d.out, "0\nINSERT\n8\n{LOGIC_LAYER}\n2\n{TITLE_BLOCK}\n10\n0.0\n20\n0.0\n66\n1\n");
        d.out.push_str(&attribs(ITEMS_FIELD, &json, 0.0, FIELD_STEP));
        let _ = write!(d.out, "0\nSEQEND\n8\n{LOGIC_LAYER}\n");
    })
}

/// The elements in the fields `attribs` of the block [`TITLE_BLOCK`].
pub fn title_block_items(attribs: &HashMap<String, String>) -> Option<Vec<FormItem>> {
    serde_json::from_str(&crate::dxf_geometry::field(attribs, ITEMS_FIELD)).ok()
}

#[cfg(test)]
mod tests;
