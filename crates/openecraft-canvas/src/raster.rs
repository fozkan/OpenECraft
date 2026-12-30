//! Picture tests (roadmap 1.4, plan section 11): a small processor rasteriser of egui's
//! tessellated output, textured and coloured triangles in screen pixels drawn the way
//! egui_glow draws them (premultiplied alpha, colours multiplied in gamma space, scissor
//! rectangles rounded to whole pixels), and the tolerance the painter's picture of a page and
//! the retained scene's are to be compared with (plan step 2); two drawings of one page by the
//! same path must be identical. Test-only: no reference pictures are stored, both pictures of a
//! comparison are drawn in the same run, and a failure writes them to [`pictures_dir`].

use egui::epaint::textures::TextureFilter;
use egui::epaint::{ClippedPrimitive, ImageData, Primitive, Vertex};
use egui::{Rect, TextureId, TexturesDelta};
use std::collections::HashMap;

/// The lines and texts of `shapes` too near to the canvas of the theme to be seen: too dark in the
/// dark one, too light in the light one, unless they lie on a sheet of the colour `paper` painted
/// before them (#1536).
pub(crate) fn lost_inks<'a>(shapes: impl IntoIterator<Item = &'a egui::Shape>, dark: bool, paper: egui::Color32) -> Vec<String> {
    fn look(shape: &egui::Shape, (dark, paper): (bool, egui::Color32), sheets: &mut Vec<Rect>, out: &mut Vec<String>) {
        if sheets.iter().any(|s| s.contains_rect(shape.visual_bounding_rect())) {
            return;
        }
        let mut ink = |c: egui::Color32, what: String| {
            let [r, g, b, a] = c.to_array();
            if a > 100 && if dark { r.max(g).max(b) < 90 } else { r.min(g).min(b) > 165 } {
                out.push(format!("{what}: {c:?}"));
            }
        };
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| look(s, (dark, paper), sheets, out)),
            egui::Shape::Rect(r) if r.fill == paper => sheets.push(r.rect),
            egui::Shape::Rect(r) if r.stroke.width > 0.0 => ink(r.stroke.color, format!("frame {:?}", r.rect)),
            egui::Shape::LineSegment { points, stroke } if stroke.width > 0.0 => ink(stroke.color, format!("line {points:?}")),
            egui::Shape::Path(p) if p.fill == paper => sheets.push(shape.visual_bounding_rect().expand(1.0)),
            egui::Shape::Path(p) if p.stroke.width > 0.0 => {
                if let egui::epaint::ColorMode::Solid(c) = p.stroke.color {
                    ink(c, format!("path {:?}", p.points));
                }
            }
            egui::Shape::Text(t) => {
                for s in &t.galley.job.sections {
                    let c = t.override_text_color.unwrap_or(if s.format.color == egui::Color32::PLACEHOLDER { t.fallback_color } else { s.format.color });
                    ink(c, format!("text {}", t.galley.text()));
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    let mut sheets = Vec::new();
    shapes.into_iter().for_each(|s| look(s, (dark, paper), &mut sheets, &mut out));
    out
}

/// A texture as the painter holds it: RGBA bytes as uploaded (premultiplied).
struct Texture {
    size: [usize; 2],
    pixels: Vec<[u8; 4]>,
    linear: bool,
}

/// The textures of a context, created and patched by the deltas of its frames.
#[derive(Default)]
pub(crate) struct Textures(HashMap<TextureId, Texture>);

impl Textures {
    /// Takes the uploads of a frame; call [`Textures::free`] after drawing it.
    pub(crate) fn set(&mut self, delta: &TexturesDelta) {
        for (id, deltas) in &delta.set {
            for d in deltas {
                let ImageData::Color(image) = &d.image;
                let pixels: Vec<[u8; 4]> = image.pixels().iter().map(|c| c.to_array()).collect();
                let linear = d.options.magnification == TextureFilter::Linear;
                let size = image.resolution();
                match d.pos {
                    None => {
                        self.0.insert(*id, Texture { size, pixels, linear });
                    }
                    Some([x0, y0]) => {
                        let t = self.0.get_mut(id).expect("a texture patched before it was set");
                        for y in 0..size[1] {
                            for x in 0..size[0] {
                                t.pixels[(y0 + y) * t.size[0] + x0 + x] = pixels[y * size[0] + x];
                            }
                        }
                    }
                }
            }
        }
    }

    /// Drops the textures a frame freed; the delta is handled then.
    pub(crate) fn free(&mut self, delta: &mut TexturesDelta) {
        for id in &delta.free {
            self.0.remove(id);
        }
        delta.clear();
    }
}

impl Texture {
    fn texel(&self, x: i64, y: i64) -> [f32; 4] {
        let (x, y) = (x.clamp(0, self.size[0] as i64 - 1) as usize, y.clamp(0, self.size[1] as i64 - 1) as usize);
        self.pixels[y * self.size[0] + x].map(|c| c as f32 / 255.0)
    }

    /// Samples at a texture coordinate, clamped to the edge, linearly or nearest.
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let (x, y) = (u * self.size[0] as f32 - 0.5, v * self.size[1] as f32 - 0.5);
        if !self.linear {
            return self.texel(x.round() as i64, y.round() as i64);
        }
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let (a, b, c, d) = (self.texel(x0, y0), self.texel(x0 + 1, y0), self.texel(x0, y0 + 1), self.texel(x0 + 1, y0 + 1));
        std::array::from_fn(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
    }
}

/// A picture in screen pixels: RGBA bytes as the framebuffer holds them.
#[derive(Clone, PartialEq)]
pub(crate) struct Picture {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) pixels: Vec<[u8; 4]>,
}

impl Picture {
    pub(crate) fn new(width: usize, height: usize, clear: [u8; 4]) -> Picture {
        Picture { width, height, pixels: vec![clear; width * height] }
    }

    /// Draws the tessellated output of a frame at `ppp` pixels per point.
    pub(crate) fn paint(&mut self, prims: &[ClippedPrimitive], textures: &Textures, ppp: f32) {
        for p in prims {
            let Primitive::Mesh(mesh) = &p.primitive else { continue };
            let Some(texture) = textures.0.get(&mesh.texture_id) else { continue };
            let scissor = self.scissor(p.clip_rect, ppp);
            for tri in mesh.indices.as_chunks::<3>().0 {
                let v = [0, 1, 2].map(|k| &mesh.vertices[tri[k] as usize]);
                self.triangle([v[0], v[1], v[2]], texture, ppp, scissor);
            }
        }
    }

    /// The clip rectangle in whole pixels, as egui_glow's `set_clip_rect` rounds it.
    fn scissor(&self, clip: Rect, ppp: f32) -> [i64; 4] {
        let r = |v: f32| (v * ppp).round() as i64;
        let (x0, y0) = (r(clip.min.x).clamp(0, self.width as i64), r(clip.min.y).clamp(0, self.height as i64));
        [x0, y0, r(clip.max.x).clamp(x0, self.width as i64), r(clip.max.y).clamp(y0, self.height as i64)]
    }

    /// One triangle: the pixels whose centres it covers, an edge through a centre
    /// counting for the triangle on its top or left (as graphics cards do), blended with
    /// premultiplied alpha (`ONE, ONE_MINUS_SRC_ALPHA`).
    fn triangle(&mut self, v: [&Vertex; 3], texture: &Texture, ppp: f32, [sx0, sy0, sx1, sy1]: [i64; 4]) {
        let p = v.map(|v| (v.pos.x * ppp, v.pos.y * ppp));
        let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
        if area == 0.0 || !area.is_finite() {
            return;
        }
        // Clockwise or not, the edges are taken so that inside is positive.
        let s = area.signum();
        let edge = |a: (f32, f32), b: (f32, f32), x: f32, y: f32| s * ((b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0));
        // A top edge is horizontal with the inside below it, a left edge goes up on the inside's left.
        let top_left = |a: (f32, f32), b: (f32, f32)| {
            let (dx, dy) = (s * (b.0 - a.0), s * (b.1 - a.1));
            (dy == 0.0 && dx > 0.0) || dy < 0.0
        };
        let edges = [(p[1], p[2]), (p[2], p[0]), (p[0], p[1])];
        let tl = edges.map(|(a, b)| top_left(a, b));
        let lo = |i: usize| p.iter().map(|q| if i == 0 { q.0 } else { q.1 }).fold(f32::INFINITY, f32::min);
        let hi = |i: usize| p.iter().map(|q| if i == 0 { q.0 } else { q.1 }).fold(f32::NEG_INFINITY, f32::max);
        let (x0, x1) = ((lo(0).floor() as i64).max(sx0), (hi(0).ceil() as i64).min(sx1));
        let (y0, y1) = ((lo(1).floor() as i64).max(sy0), (hi(1).ceil() as i64).min(sy1));
        let colors = v.map(|v| v.color.to_array().map(|c| c as f32 / 255.0));
        for y in y0..y1 {
            for x in x0..x1 {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let w = std::array::from_fn::<f32, 3, _>(|i| edge(edges[i].0, edges[i].1, cx, cy));
                if (0..3).any(|i| w[i] < 0.0 || (w[i] == 0.0 && !tl[i])) {
                    continue;
                }
                let sum = w[0] + w[1] + w[2];
                let b = w.map(|w| w / sum);
                let lerp = |f: &dyn Fn(usize) -> f32| b[0] * f(0) + b[1] * f(1) + b[2] * f(2);
                let tex = texture.sample(lerp(&|i| v[i].uv.x), lerp(&|i| v[i].uv.y));
                let src: [f32; 4] = std::array::from_fn(|c| lerp(&|i| colors[i][c]) * tex[c]);
                let dst = &mut self.pixels[y as usize * self.width + x as usize];
                let d = dst.map(|c| c as f32 / 255.0);
                let rgb = |c: usize| src[c] + d[c] * (1.0 - src[3]);
                let alpha = src[3] * (1.0 - d[3]) + d[3];
                *dst = [rgb(0), rgb(1), rgb(2), alpha].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
    }

    /// The picture as PNG (opaque: what the window shows).
    pub(crate) fn png(&self) -> Vec<u8> {
        let pixels = self.pixels.iter().map(|&[r, g, b, _]| egui::Color32::from_rgb(r, g, b)).collect();
        let image = egui::ColorImage::new([self.width, self.height], pixels);
        openecraft_ui::bug_report::png(&image).expect("png")
    }
}

/// A channel differing by more than this counts as a differing pixel.
pub(crate) const PIXEL_TOLERANCE: u8 = 24;
/// At most this share of the pixels may differ.
pub(crate) const SHARE_TOLERANCE: f64 = 0.005;
/// A 3 × 3 block of pixels that all differ by more than this is a missing or moved object.
pub(crate) const BLOCK_TOLERANCE: u8 = 64;

/// The largest difference of a channel per pixel.
pub(crate) fn difference(a: &Picture, b: &Picture) -> Vec<u8> {
    assert_eq!((a.width, a.height), (b.width, b.height), "pictures of different sizes");
    a.pixels.iter().zip(&b.pixels).map(|(p, q)| (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap_or(0)).collect()
}

/// Whether two pictures of a page are the same within the tolerance of the plan: at most
/// 0.5 % of the pixels differ by more than 24 of 255 in a channel, and no 3 × 3 block
/// differs entirely by more than 64. The error says what was found.
pub(crate) fn within_tolerance(a: &Picture, b: &Picture) -> Result<(), String> {
    let diff = difference(a, b);
    let over = diff.iter().filter(|d| **d > PIXEL_TOLERANCE).count();
    let share = over as f64 / diff.len().max(1) as f64;
    if share > SHARE_TOLERANCE {
        return Err(format!("{over} pixels ({:.2} %) differ by more than {PIXEL_TOLERANCE}", share * 100.0));
    }
    let w = a.width;
    for y in 1..a.height.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            if (0..9).all(|i| diff[(y + i / 3 - 1) * w + x + i % 3 - 1] > BLOCK_TOLERANCE) {
                return Err(format!("the 3 × 3 block around ({x}, {y}) differs by more than {BLOCK_TOLERANCE}"));
            }
        }
    }
    Ok(())
}

/// The folder failure pictures go to: `pictures/` in cargo's target folder (`CARGO_TARGET_DIR`
/// when set, else the workspace's `target/`).
pub(crate) fn pictures_dir() -> std::path::PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"));
    target.join("pictures")
}

/// Writes both pictures of `name` and their difference as PNG to `dir` and returns where they
/// are, or why they could not be written, for the error of a test.
pub(crate) fn write_pictures(dir: &std::path::Path, name: &str, a: &Picture, b: &Picture) -> String {
    let diff = difference(a, b);
    let pixels = diff.iter().map(|&d| [d.saturating_mul(4), d.saturating_mul(4), d.saturating_mul(4), 255]).collect();
    let d = Picture { width: a.width, height: a.height, pixels };
    let written = std::fs::create_dir_all(dir).and_then(|_| {
        for (suffix, p) in [("a", a), ("b", b), ("diff", &d)] {
            std::fs::write(dir.join(format!("{name}.{suffix}.png")), p.png())?;
        }
        Ok(())
    });
    match written {
        Ok(()) => format!("pictures in {}", dir.display()),
        Err(w) => format!("pictures not written: {w}"),
    }
}

/// Compares two pictures of `name` within the tolerance; a failure writes both and their
/// difference to `dir` and names them in the error.
pub(crate) fn compare_in(dir: &std::path::Path, name: &str, a: &Picture, b: &Picture) -> Result<(), String> {
    within_tolerance(a, b).map_err(|e| format!("{name}: {e} ({})", write_pictures(dir, name, a, b)))
}

#[cfg(test)]
mod tests;
