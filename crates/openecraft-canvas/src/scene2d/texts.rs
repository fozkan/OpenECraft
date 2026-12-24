//! The texts of a page scene (roadmap 1.4, plan step 5): laid out by egui as the painter lays them
//! out, at the size they have on the screen, and kept in the geometry of their chunk as squares in
//! page millimetres with their places in egui's font atlas ([`role::TEXT`]). Only chunks near the
//! view are laid out ([`Scene::lay_out`]), once: a pan lays out what comes near, a zoom scales the
//! squares until it rests. When egui rebuilds its atlas ([`Texts`]) they are laid out again.

use super::{flag, ink_code, role, tessellate, Call, Chunk, Scene, Tess, Vertex, View};
use crate::editor::{lean, skewed, text_em, text_mesh, text_shapes, SMALLEST_TEXT};
use egui::{pos2, Color32, FontId, Galley, Painter, Pos2, Rect, Vec2};
use openecraft_core::geom::P;
use openecraft_core::render::{Ink, TextStyle};
use std::sync::Arc;
use std::time::Duration;

/// How long after its last step a zoom rests, seconds: texts are laid out again at their new size.
const REST: f64 = 0.15;
/// The bytes of laid out texts away from the view that are kept.
const FAR_BYTES: usize = 8 << 20;

/// The area the texts of a chunk lie in at most, and the largest em of them, mm.
#[derive(Clone, Copy, Debug)]
pub(super) struct Extent {
    area: Rect,
    largest: f32,
}

/// How the texts of a chunk were laid out: with which atlas ([`Texts::atlas`]), at which zoom, and
/// the bytes they take.
#[derive(Clone, Copy, Debug)]
pub(super) struct Laid {
    atlas: u64,
    zoom: f32,
    bytes: usize,
}

/// What an editor remembers of the texts of its scene between frames. Every window has an editor
/// and a scene of its own, so windows of different scale never share the texts laid out.
pub struct Texts {
    /// A text laid out in every frame. egui forgets its laid out texts together with its font atlas
    /// and for another scale, so another one than in the frame before says that the places of all
    /// glyphs are void.
    probe: Option<Arc<Galley>>,
    /// Counts the atlases seen.
    atlas: u64,
    zoom: f32,
    /// When the zoom changed last.
    zoomed: f64,
    /// [`FAR_BYTES`], less in tests.
    far_bytes: usize,
}

impl Default for Texts {
    fn default() -> Self {
        Texts { probe: None, atlas: 0, zoom: 0.0, zoomed: f64::NEG_INFINITY, far_bytes: FAR_BYTES }
    }
}

impl Texts {
    /// Whether the places of the glyphs changed since the frame before: egui rebuilt its font atlas
    /// (full, other fonts) or draws at another scale.
    fn atlas_rebuilt(&mut self, painter: &Painter) -> bool {
        let now = painter.layout_no_wrap("0".to_string(), FontId::proportional(8.0), Color32::BLACK);
        let before = self.probe.replace(Arc::clone(&now));
        let rebuilt = before.is_some_and(|b| !Arc::ptr_eq(&b, &now));
        self.atlas += u64::from(rebuilt);
        rebuilt
    }

    /// Seconds until the zoom rests; none left: it rests.
    fn until_rest(&mut self, zoom: f32, now: f64) -> f64 {
        if self.zoom != zoom {
            self.zoomed = if self.zoom == 0.0 { f64::NEG_INFINITY } else { now };
            self.zoom = zoom;
        }
        REST - (now - self.zoomed)
    }
}

/// What [`Scene::lay_out`] did: the texts it laid out, and whether the atlas was rebuilt.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LaidOut {
    pub texts: usize,
    pub atlas_rebuilt: bool,
}

/// The painter that lays out the texts, and the points per millimetre they are laid out for.
pub(super) struct Layout<'a> {
    painter: &'a Painter,
    zoom: f32,
}

/// The extent of the texts among `calls`; none without texts.
pub(super) fn extent(calls: &[Call]) -> Option<Extent> {
    let mut out: Option<Extent> = None;
    for c in calls {
        let Call::Text(pos, text, st, _) = c else { continue };
        let em = text_em(st);
        // No letter is wider and no line higher than one and a half em.
        let reach = em * 1.5 * st.width.max(1.0) * (text.chars().count() + 1) as f32;
        let area = Rect::from_center_size(pos2(pos.x, pos.y), Vec2::splat(2.0 * reach));
        out = Some(out.map_or(Extent { area, largest: em }, |e| Extent { area: e.area.union(area), largest: e.largest.max(em) }));
    }
    out
}

impl Chunk {
    /// The ems of its texts, mm.
    fn ems(&self) -> impl Iterator<Item = f32> + '_ {
        self.calls.iter().filter_map(|c| if let Call::Text(_, _, st, _) = c { Some(text_em(st)) } else { None })
    }
}

impl Scene {
    /// Lays out the texts near what `painter` shows at `view` (up to one view away) that are not laid
    /// out yet, or for another size or atlas; asks for a frame when some wait for the zoom to rest.
    pub fn lay_out(&mut self, texts: &mut Texts, painter: &Painter, view: &View) -> LaidOut {
        let mut out = LaidOut { texts: 0, atlas_rebuilt: texts.atlas_rebuilt(painter) };
        let zoom = view.zoom;
        let left = texts.until_rest(zoom, painter.ctx().input(|i| i.time));
        let page = |s: Pos2| ((s - view.origin) / zoom).to_pos2();
        let clip = painter.clip_rect();
        let near = Rect::from_min_max(page(clip.min), page(clip.max)).expand2(clip.size() / zoom);
        let (mut waiting, mut far) = (false, 0);
        for c in &mut self.chunks {
            let Some(extent) = c.texts else { continue };
            if !near.intersects(extent.area) {
                let bytes = c.laid.map_or(0, |l| l.bytes);
                if bytes > 0 && far + bytes > texts.far_bytes {
                    c.geometry = Arc::new(tessellate(&c.calls, None));
                    self.changed = true;
                    c.laid = None;
                } else {
                    far += bytes;
                }
                continue;
            }
            let shown = |em: f32, zoom: f32| em * zoom >= SMALLEST_TEXT;
            if !shown(extent.largest, zoom) {
                continue;
            }
            if let Some(l) = c.laid.filter(|l| l.atlas == texts.atlas) {
                if l.zoom == zoom {
                    continue;
                }
                // Texts too small to be drawn when laid out are not there to be scaled.
                if left > 0.0 && !c.ems().any(|em| shown(em, zoom) && !shown(em, l.zoom)) {
                    waiting = true;
                    continue;
                }
            }
            out.texts += c.ems().filter(|em| shown(*em, zoom)).count();
            let g = tessellate(&c.calls, Some(&Layout { painter, zoom }));
            let glyphs = g.vertices.iter().filter(|v| v.role == role::TEXT).count();
            // Four vertices and six indices each.
            c.laid = Some(Laid { atlas: texts.atlas, zoom, bytes: glyphs * (size_of::<Vertex>() + 6) });
            if *c.geometry != g {
                c.geometry = Arc::new(g);
                self.changed = true;
            }
        }
        if waiting {
            painter.ctx().request_repaint_after(Duration::from_secs_f64(left));
        }
        out
    }
}

impl Tess {
    /// The squares of a text's glyphs and its underline: each copy of the text around its top left
    /// corner, which the view rounds to pixels where egui does.
    pub(super) fn text(&mut self, layout: &Layout, pos: P, text: &str, st: &TextStyle, ink: Ink) {
        let Layout { painter, zoom } = *layout;
        // Laid out in black, a vertex tells what else it is drawn with: the colours of the glyph
        // itself (white) and the edge of an underline (transparent).
        for mut shape in text_shapes(painter, Pos2::ZERO, zoom, text, st, Color32::BLACK) {
            let at = std::mem::take(&mut shape.pos);
            // Atlas places in texels: they stay when the atlas grows.
            let (mesh, round) = match lean(st) {
                Some((k, wide)) => (skewed(painter, &shape, k, wide, [1, 1]), 0),
                None => (text_mesh(painter, &shape, [1, 1]), flag::ROUND),
            };
            let from = self.g.indices.len() as u32;
            let first = self.g.vertices.len() as u32;
            let detail = self.detail;
            self.g.vertices.extend(mesh.vertices.iter().map(|v| {
                let [r, _, _, a] = v.color.to_array();
                Vertex {
                    pos: [pos.x + at.x / zoom, pos.y + at.y / zoom],
                    normal: [v.pos.x / zoom, v.pos.y / zoom],
                    width: text_em(st),
                    radius: f32::from(a) / 255.0,
                    detail,
                    ink: ink_code(ink),
                    role: role::TEXT,
                    flags: round | if r > 0 { flag::COLORED } else { 0 },
                    uv: [v.uv.x as u16, v.uv.y as u16],
                }
            }));
            self.g.indices.extend(mesh.indices.iter().map(|i| first + i));
            self.piece(from);
        }
    }
}

#[cfg(test)]
mod tests;
