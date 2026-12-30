//! The graphics card renderer of a page scene (roadmap 1.4, plan step 3): the vertices of every
//! chunk in one buffer of the page ([`CardPage`]) that stays on the card between frames, a
//! range per chunk; a changed chunk is rewritten in place when it fits, otherwise appended, and
//! the buffer is compacted when a quarter of it is unused. [`PageBuffer::plan`] turns the scene
//! into draw calls, contiguous ranges joined, with the pictures between them left to the painter.
//! One shader program, the twin of [`super::View::vertex`], places the vertices by the view and the
//! palette (uniforms) and takes the glyphs from egui's font texture: a pan or zoom sends no geometry
//! but texts laid out ([`super::texts`]). Drawn through an
//! `egui_glow::CallbackFn` as `panel_ui/gpu3d.rs`. The program and the buffers are made and filled
//! before the frame is drawn ([`PageGpu::prepare`]): when that fails the painter draws the same frame.

use super::texts::LaidOut;
use super::{flag, role, Geometry, Key, Piece, Scene, Vertex};
use crate::editor::Palette;
use egui::Rect;
use glow::HasContext;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Whether the pages are drawn with the graphics card: as `setting` says (Settings › Appearance ›
/// Graphics card), unless `OEC_GPU_PAGES` (1 or 0 when the program starts) says otherwise, for tests.
pub fn wanted(setting: bool) -> bool {
    static VAR: OnceLock<Option<String>> = OnceLock::new();
    overridden(VAR.get_or_init(|| std::env::var("OEC_GPU_PAGES").ok()).as_deref(), setting)
}

fn overridden(var: Option<&str>, setting: bool) -> bool {
    match var {
        Some("1") => true,
        Some("0") => false,
        _ => setting,
    }
}

/// Where a chunk lies in the buffer: its geometry, first vertex and index, its vertices, and the room it has.
#[derive(Debug, Default)]
struct Slot {
    geometry: Arc<Geometry>,
    vertex: u32,
    index: u32,
    vertices: u32,
    /// It draws only its indices, one after the other: most chunks, whose geometry a plan need not read.
    plain: Option<u32>,
    vertex_room: u32,
    index_room: u32,
}

/// The vertices and indices of a page as the graphics card holds them, and what of them it
/// has not been sent yet.
#[derive(Debug, Default)]
pub struct PageBuffer {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// By chunk, in the order of the scene.
    slots: Vec<(Key, Slot)>,
    /// Changed since sent: everything, or these vertices and indices.
    pub full: bool,
    pub dirty_vertices: Option<Range<usize>>,
    pub dirty_indices: Option<Range<usize>>,
    /// Bytes written by the last [`PageBuffer::update`].
    written: usize,
}

/// One step of drawing a scene: triangles of the buffer (index ranges, each a draw call), or
/// the picture of a call (chunk, call) drawn by the painter.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Draw(Vec<Range<u32>>),
    Painter(usize, u32),
}

/// What a frame cost: bytes changed for the card and draw calls (counted without GL: a buffer on
/// the card that has to grow is sent whole, which is not in it).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SceneStats {
    pub bytes: usize,
    pub draw_calls: usize,
    pub painter_calls: usize,
    /// The texts laid out ([`Scene::lay_out`]).
    pub texts: LaidOut,
    /// The page was recorded: something it depends on changed ([`super::state::State`]).
    pub recorded: bool,
    /// The bytes the page takes, in memory and on the card, and those of the pages kept beside it.
    pub page_bytes: usize,
    pub kept_bytes: usize,
    pub kept_pages: usize,
}

fn join(dirty: &mut Option<Range<usize>>, r: Range<usize>) {
    *dirty = Some(dirty.take().map_or(r.clone(), |d| d.start.min(r.start)..d.end.max(r.end)));
}

fn bytes(g: &Geometry) -> usize {
    g.vertices.len() * size_of::<Vertex>() + g.indices.len() * 4
}

/// The index range of a piece of a chunk; None: drawn by the painter.
fn indices_of(piece: &Piece) -> Option<Range<u32>> {
    match piece {
        Piece::Mesh(r) | Piece::Dashed(_, r) | Piece::Circle(_, r) => Some(r.clone()),
        Piece::Painter(_) => None,
    }
}

/// The indices of a chunk drawn from the first to the last without a picture between.
fn plain(g: &Geometry) -> Option<u32> {
    let end = g.pieces.iter().try_fold(0, |at, piece| indices_of(piece).filter(|r| r.start == at).map(|r| r.end));
    end.filter(|end| *end as usize == g.indices.len())
}

/// Joins `r` to the last of `ranges` when it goes on there.
fn add(ranges: &mut Vec<Range<u32>>, r: Range<u32>) {
    match ranges.last_mut() {
        _ if r.is_empty() => {}
        Some(last) if last.end == r.start => last.end = r.end,
        _ => ranges.push(r),
    }
}

impl PageBuffer {
    /// Takes the chunks of `scene`; returns the bytes it changed, to be sent.
    pub fn update(&mut self, scene: &Scene) -> usize {
        self.written = 0;
        // The same chunks as before, as while something is dragged, are found without a search.
        if !self.slots.iter().map(|s| s.0).eq(scene.chunks.iter().map(|c| c.key)) {
            let mut old: HashMap<Key, Slot> = std::mem::take(&mut self.slots).into_iter().collect();
            self.slots = scene.chunks.iter().map(|c| (c.key, old.remove(&c.key).unwrap_or_default())).collect();
        }
        for (at, c) in scene.chunks.iter().enumerate() {
            let (g, s) = (&c.geometry, &self.slots[at].1);
            if Arc::ptr_eq(&s.geometry, g) {
                continue;
            }
            let (nv, ni) = (g.vertices.len() as u32, g.indices.len() as u32);
            match s {
                s if nv <= s.vertex_room && ni <= s.index_room => {
                    let (v, i) = (s.vertex, s.index);
                    self.write(v, i, g);
                    let s = &mut self.slots[at].1;
                    (s.geometry, s.vertices, s.plain) = (Arc::clone(g), nv, plain(g));
                }
                _ => {
                    let (v, i) = (self.vertices.len() as u32, self.indices.len() as u32);
                    self.vertices.extend_from_slice(&g.vertices);
                    self.indices.extend(g.indices.iter().map(|x| x + v));
                    self.written += bytes(g);
                    join(&mut self.dirty_vertices, v as usize..self.vertices.len());
                    join(&mut self.dirty_indices, i as usize..self.indices.len());
                    self.slots[at].1 = Slot { geometry: Arc::clone(g), vertex: v, index: i, vertices: nv, plain: plain(g), vertex_room: nv, index_room: ni };
                }
            }
        }
        let used: usize = self.slots.iter().map(|(_, s)| s.vertices as usize).sum();
        if (self.vertices.len() - used) * 4 > self.vertices.len() {
            self.compact(scene);
        }
        self.written
    }

    /// Rewrites a chunk's geometry at vertex `v` and index `i`.
    fn write(&mut self, v: u32, i: u32, g: &Geometry) {
        let (v, i) = (v as usize, i as usize);
        self.vertices[v..v + g.vertices.len()].copy_from_slice(&g.vertices);
        for (k, x) in g.indices.iter().enumerate() {
            self.indices[i + k] = x + v as u32;
        }
        join(&mut self.dirty_vertices, v..v + g.vertices.len());
        join(&mut self.dirty_indices, i..i + g.indices.len());
        self.written += bytes(g);
    }

    /// The buffer again with the chunks of `scene` in drawing order and no room left over.
    fn compact(&mut self, scene: &Scene) {
        *self = PageBuffer::default();
        self.update(scene);
        self.full = true;
        (self.dirty_vertices, self.dirty_indices) = (None, None);
        self.written = self.pending_bytes();
    }

    /// Bytes not yet sent.
    pub fn pending_bytes(&self) -> usize {
        if self.full {
            return self.vertices.len() * size_of::<Vertex>() + self.indices.len() * 4;
        }
        self.dirty_vertices.as_ref().map_or(0, |r| r.len() * size_of::<Vertex>()) + self.dirty_indices.as_ref().map_or(0, |r| r.len() * 4)
    }

    /// The steps that draw `scene` (taken by [`PageBuffer::update`]) in its order.
    pub fn plan(&self, scene: &Scene) -> Vec<Step> {
        let mut steps = Vec::new();
        let mut ranges: Vec<Range<u32>> = Vec::new();
        for (ci, (c, (_, slot))) in scene.chunks.iter().zip(&self.slots).enumerate() {
            if let Some(n) = slot.plain {
                add(&mut ranges, slot.index..slot.index + n);
                continue;
            }
            for piece in &c.geometry.pieces {
                match indices_of(piece) {
                    Some(r) => add(&mut ranges, slot.index + r.start..slot.index + r.end),
                    None => {
                        if !ranges.is_empty() {
                            steps.push(Step::Draw(std::mem::take(&mut ranges)));
                        }
                        if let Piece::Painter(i) = piece {
                            steps.push(Step::Painter(ci, *i));
                        }
                    }
                }
            }
        }
        if !ranges.is_empty() {
            steps.push(Step::Draw(ranges));
        }
        steps
    }

    /// Takes what is to be sent: everything, or the changed vertices and indices.
    fn take_pending(&mut self) -> (bool, Option<Range<usize>>, Option<Range<usize>>) {
        (std::mem::take(&mut self.full), self.dirty_vertices.take(), self.dirty_indices.take())
    }
}

/// The bytes of vertices as the shader reads them (40 each, little endian).
pub fn vertex_bytes(vs: &[Vertex]) -> Vec<u8> {
    let mut out = Vec::with_capacity(size_of_val(vs));
    for v in vs {
        for f in [v.pos[0], v.pos[1], v.normal[0], v.normal[1], v.width, v.radius, v.detail] {
            out.extend_from_slice(&f.to_le_bytes());
        }
        out.extend_from_slice(&v.ink.to_le_bytes());
        out.extend_from_slice(&v.role.to_le_bytes());
        out.extend_from_slice(&v.flags.to_le_bytes());
        out.extend_from_slice(&v.uv[0].to_le_bytes());
        out.extend_from_slice(&v.uv[1].to_le_bytes());
    }
    out
}

fn index_bytes(is: &[u32]) -> Vec<u8> {
    is.iter().flat_map(|i| i.to_le_bytes()).collect()
}

/// The palette as the shader takes it: the colours of the inks in the order of [`super::ink_code`]
/// (premultiplied, 0 to 1), and whether the canvas is dark.
pub fn palette_uniform(pal: &Palette) -> ([[f32; 4]; 14], bool) {
    let mut out = [[0.0; 4]; 14];
    for (i, c) in out.iter_mut().enumerate() {
        *c = pal.ink(super::ink_of(i as u32)).to_array().map(|x| f32::from(x) / 255.0);
    }
    (out, pal.dark)
}

/// How a callback shows the scene: the screen point of the page origin, points per millimetre
/// and the palette.
#[derive(Clone, Copy)]
pub struct Uniforms {
    pub origin: egui::Pos2,
    pub zoom: f32,
    pub palette: [[f32; 4]; 14],
    pub dark: bool,
}

/// What the editors of a window and the paint callbacks share: the program, whether the graphics card
/// could not draw, and the buffers of pages no longer kept, deleted when the context is current.
#[derive(Default)]
struct Shared {
    program: Mutex<Option<glow::Program>>,
    failed: AtomicBool,
    dropped: Mutex<Vec<Names>>,
    /// The next page sent is refused, as a card without memory left does.
    #[cfg(test)]
    refuse: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    /// The painter draws the pages from now on; logged once.
    fn give_up(&self, why: &str) {
        if !self.failed.swap(true, Ordering::Relaxed) {
            log::warn!("pages on the processor: {why}");
        }
    }
}

/// The vertex array of a page and its vertex and index buffers.
#[derive(Clone, Copy)]
struct Names {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ibo: glow::Buffer,
}

/// The buffers of a page on the card, held by the page and by the callbacks that still draw it.
struct Card {
    names: Names,
    shared: Arc<Shared>,
}

impl Drop for Card {
    fn drop(&mut self) {
        lock(&self.shared.dropped).push(self.names);
    }
}

fn size_of_buffers(vertices: usize, indices: usize) -> usize {
    vertices * size_of::<Vertex>() + indices * 4
}

/// A page on the graphics card: its buffer, what draws it, and the buffers on the card with the
/// vertices and indices they have room for.
#[derive(Default)]
pub struct CardPage {
    buffer: PageBuffer,
    pub steps: Vec<Step>,
    calls: SceneStats,
    card: Option<Arc<Card>>,
    room: (usize, usize),
}

impl CardPage {
    /// The bytes of the vertices and indices of the page.
    pub fn geometry_bytes(&self) -> usize {
        size_of_buffers(self.buffer.vertices.len(), self.buffer.indices.len())
    }

    /// The bytes it takes, in memory and on the card.
    pub fn bytes(&self) -> usize {
        size_of_buffers(self.buffer.vertices.capacity(), self.buffer.indices.capacity()) + size_of_buffers(self.room.0, self.room.1)
    }
}

/// The graphics card renderer of the pages, shared by the editors of a window (cloned).
#[derive(Clone, Default)]
pub struct PageGpu {
    /// The context egui paints with; without one (tests) nothing is sent.
    gl: Option<Arc<glow::Context>>,
    shared: Arc<Shared>,
}

impl PageGpu {
    pub fn new(gl: &Arc<glow::Context>) -> PageGpu {
        PageGpu { gl: Some(Arc::clone(gl)), shared: Arc::default() }
    }

    /// Whether it draws with this context.
    pub fn draws_with(&self, gl: &Arc<glow::Context>) -> bool {
        self.gl.as_ref().is_some_and(|own| Arc::ptr_eq(own, gl))
    }

    /// Whether both are clones of one: pages sent by the one are drawn by the other.
    pub fn same(&self, other: &PageGpu) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared)
    }

    /// The graphics card cannot draw the pages (no OpenGL 3 / WebGL 2, or an error).
    pub fn failed(&self) -> bool {
        self.shared.failed.load(Ordering::Relaxed)
    }

    /// Marks the renderer as failed, as a GL error does.
    #[cfg(test)]
    pub fn fail(&self) {
        self.shared.give_up("a test");
    }

    #[cfg(test)]
    pub fn refuse_next(&self) {
        self.shared.refuse.store(true, Ordering::Relaxed);
    }

    /// Deletes the buffers of the pages dropped since; called while no frame is being drawn.
    pub fn free_dropped(&self) {
        let Some(gl) = &self.gl else { return };
        for n in std::mem::take(&mut *lock(&self.shared.dropped)) {
            // SAFETY: the context egui paints with, current while the UI runs, on its thread.
            unsafe {
                gl.delete_vertex_array(n.vao);
                gl.delete_buffer(n.vbo);
                gl.delete_buffer(n.ibo);
            }
        }
    }

    /// Takes `scene` into `page` if it changed and sends it to the card: what the frame costs. None:
    /// the card cannot draw it, the painter has to.
    pub fn prepare(&self, page: &mut CardPage, scene: &mut Scene) -> Option<SceneStats> {
        if self.failed() {
            return None;
        }
        let mut bytes = 0;
        if std::mem::take(&mut scene.changed) {
            bytes = page.buffer.update(scene);
            page.steps = page.buffer.plan(scene);
            let draw_calls = page.steps.iter().map(|st| if let Step::Draw(r) = st { r.len() } else { 0 }).sum();
            let painter_calls = page.steps.iter().filter(|st| matches!(st, Step::Painter(..))).count();
            page.calls = SceneStats { draw_calls, painter_calls, ..Default::default() };
        }
        let sent = self.gl.as_ref().map_or(Ok(()), |gl| self.send(gl, page));
        #[cfg(test)]
        let sent = sent.and_then(|()| if self.shared.refuse.swap(false, Ordering::Relaxed) { Err("a test".into()) } else { Ok(()) });
        if let Err(why) = sent {
            self.shared.give_up(&why);
            return None;
        }
        Some(SceneStats { bytes, ..page.calls })
    }

    /// Sends what changed of the page, with its buffers and the program made when missing; buffers
    /// that became too small grow by half and take all of it.
    fn send(&self, gl: &glow::Context, page: &mut CardPage) -> Result<(), String> {
        if page.card.is_some() && page.buffer.pending_bytes() == 0 {
            return Ok(());
        }
        clear_errors(gl);
        {
            let mut program = lock(&self.shared.program);
            if program.is_none() {
                *program = Some(new_program(gl)?);
            }
        }
        if page.card.is_none() {
            page.card = Some(Arc::new(Card { names: new_buffers(gl)?, shared: Arc::clone(&self.shared) }));
        }
        let Some(card) = &page.card else { return Ok(()) };
        let (full, v, i) = page.buffer.take_pending();
        let (nv, ni) = (page.buffer.vertices.len(), page.buffer.indices.len());
        let grow = nv > page.room.0 || ni > page.room.1;
        // SAFETY: plain OpenGL calls on the context egui paints with, current while the UI runs, on
        // its thread; the bound vertex array holds the index buffer.
        unsafe {
            gl.bind_vertex_array(Some(card.names.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(card.names.vbo));
            if grow {
                page.room = if page.room == (0, 0) { (nv, ni) } else { (nv + nv / 2, ni + ni / 2) };
                gl.buffer_data_size(glow::ARRAY_BUFFER, gl_size(page.room.0 * size_of::<Vertex>())?, glow::DYNAMIC_DRAW);
                gl.buffer_data_size(glow::ELEMENT_ARRAY_BUFFER, gl_size(page.room.1 * 4)?, glow::DYNAMIC_DRAW);
            }
            let (v, i) = if full || grow { (Some(0..nv), Some(0..ni)) } else { (v, i) };
            if let Some(r) = v.filter(|r| !r.is_empty()) {
                gl.buffer_sub_data_u8_slice(glow::ARRAY_BUFFER, (r.start * size_of::<Vertex>()) as i32, &vertex_bytes(&page.buffer.vertices[r]));
            }
            if let Some(r) = i.filter(|r| !r.is_empty()) {
                gl.buffer_sub_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, (r.start * 4) as i32, &index_bytes(&page.buffer.indices[r]));
            }
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            error_of(gl)
        }
    }

    /// A shape that draws the index `ranges` of `page` ([`PageGpu::prepare`]) into `rect`.
    pub fn shape(&self, ctx: &egui::Context, page: &CardPage, rect: Rect, ranges: Vec<Range<u32>>, u: Uniforms) -> egui::Shape {
        let (shared, card, program, ctx) = (Arc::clone(&self.shared), page.card.clone(), *lock(&self.shared.program), ctx.clone());
        let callback = egui_glow::CallbackFn::new(move |info, painter| {
            let (Some(card), Some(program), false) = (&card, program, shared.failed.load(Ordering::Relaxed)) else { return };
            let font = painter.texture(egui::TextureId::default());
            if let Err(why) = paint(painter.gl(), program, card.names.vao, &info, &ranges, &u, font) {
                shared.give_up(&why);
                ctx.request_repaint();
            }
        });
        egui::Shape::Callback(egui::PaintCallback { rect, callback: Arc::new(callback) })
    }
}

/// [`super::View::vertex`] on the graphics card: rounding to pixels, widths, feathering, caps and
/// the dark rule of the palette, the corners of glyphs; circles, dashes and glyphs are finished by
/// the fragment shader.
const VERTEX: &str = "
uniform vec2 u_origin;
uniform float u_zoom;
uniform float u_ppp;
uniform vec4 u_viewport;
uniform vec4 u_pal[14];
uniform float u_dark;
in vec2 a_pos;
in vec2 a_normal;
in vec3 a_size;
in uint a_ink;
in uint a_kind;
in uvec2 a_uv;
out vec4 v_color;
out vec2 v_local;
out vec4 v_shape;
float center(float x) { return (floor(x * u_ppp) + 0.5) / u_ppp; }
float pixels(float x) { return floor(x * u_ppp + 0.5) / u_ppp; }
vec2 rot90(vec2 n) { return vec2(n.y, -n.x); }
vec4 ink(uint code) {
    if ((code & 0x80000000u) == 0u) {
        return u_pal[int(min(code, 13u))];
    }
    vec3 rgb = vec3(float((code >> 16u) & 255u), float((code >> 8u) & 255u), float(code & 255u));
    if (u_dark > 0.5 && max(rgb.r, max(rgb.g, rgb.b)) < 64.0) {
        return u_pal[0];
    }
    // As `Palette::ink`: on a light sheet dimmed with the paper.
    return vec4(rgb / 255.0 * (u_dark > 0.5 ? vec3(1.0) : u_pal[13].rgb), 1.0);
}
void main() {
    uint role = a_kind & 65535u;
    uint flags = a_kind >> 16u;
    float width = a_size.x;
    float radius = a_size.y;
    float detail = a_size.z;
    v_local = vec2(0.0);
    v_shape = vec4(0.0);
    if ((detail > 0.0 && detail * u_zoom * u_ppp < 0.5) || (role == 9u && width * u_zoom < 3.0)) {
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        v_color = vec4(0.0);
        return;
    }
    float f = 1.0 / u_ppp;
    float w = max(width * u_zoom, 1.0);
    vec2 c = u_origin + a_pos * u_zoom;
    bool collapsed = false;
    if ((flags & 3u) != 0u) {
        bool vertical = (flags & 1u) != 0u;
        bool low = (flags & 4u) != 0u;
        float q = 0.25 / u_ppp;
        float odd = fract(u_ppp * w * 0.5 + 0.25);
        bool middle = w <= f || odd > 0.5;
        float across = vertical ? c.x : c.y;
        across = middle ? center(across) : pixels(across);
        bool dashed = (flags & 64u) != 0u;
        float at = vertical ? c.y : c.x;
        float along = dashed ? at : center(at + (low ? q : -q));
        float other = center((vertical ? u_origin.y : u_origin.x) + radius * u_zoom + (low ? -q : q));
        collapsed = !dashed && along == other;
        c = vertical ? vec2(across, along) : vec2(along, across);
    }
    vec2 n = collapsed ? vec2(0.0) : a_normal;
    vec4 color = ink(a_ink);
    vec2 pos = c;
    if (role == 8u) {
        float r = max(radius * u_zoom, 1.0);
        bool filled = (flags & 32u) != 0u;
        float reach = r + (filled ? 0.0 : w) + f;
        v_local = a_normal * reach;
        v_shape = vec4(r, filled ? 0.0 : w, filled ? 1.0 : 0.0, 1.0);
        pos = c + v_local;
    } else if (role == 9u) {
        if ((flags & 128u) != 0u) {
            c = vec2(pixels(c.x), pixels(c.y));
        }
        if ((flags & 256u) != 0u) {
            color = vec4(color.a);
        }
        color *= radius;
        pos = c + a_normal * u_zoom;
        v_local = vec2(a_uv);
        v_shape = vec4(0.0, 0.0, 0.0, 3.0);
    } else {
        bool thin = w <= 0.9 * f;
        if (thin && (flags & 32u) != 0u) {
            c += 0.5 * (f - w) * n;
        }
        float inner = 0.5 * (w - f);
        float outer = 0.5 * (w + f);
        vec2 cap = (flags & 8u) != 0u ? rot90(n) * f : ((flags & 16u) != 0u ? -rot90(n) * f : vec2(0.0));
        vec4 none = vec4(0.0);
        if (role == 1u) { pos = c - 0.5 * f * n; }
        else if (role == 2u) { pos = c + 0.5 * f * n; color = none; }
        else if (role == 3u) { pos = thin ? c + n * f : c + n * outer + cap; color = none; }
        else if (role == 4u) { pos = thin ? c : c + n * inner; color = thin ? color * (w / f) : color; }
        else if (role == 5u) { pos = thin ? c : c - n * inner; color = thin ? color * (w / f) : color; }
        else if (role == 6u) { pos = thin ? c - n * f : c - n * outer + cap; color = none; }
        else if (role == 7u) { pos = thin ? c - n * f : c - n * outer; }
        else { pos = c; }
        if ((flags & 64u) != 0u) {
            v_shape = vec4(radius * u_zoom, 0.0, 0.0, 2.0);
        }
    }
    v_color = color;
    vec2 px = pos * u_ppp;
    gl_Position = vec4((px.x - u_viewport.x) / u_viewport.z * 2.0 - 1.0, 1.0 - (px.y - u_viewport.y) / u_viewport.w * 2.0, 0.0, 1.0);
}
";

/// Circles by their distance (the stroke outside the radius, as egui's), dashes by the
/// distance along the line (1.5 and 1.0 times `zoom.max(0.5)` points), glyphs from the font atlas
/// (premultiplied, multiplied by the colour as egui does; its size is that of this frame).
const FRAGMENT: &str = "
uniform float u_zoom;
uniform float u_ppp;
uniform sampler2D u_font;
in vec4 v_color;
in vec2 v_local;
in vec4 v_shape;
out vec4 o_color;
void main() {
    float f = 1.0 / u_ppp;
    if (v_shape.w > 2.5) {
        o_color = v_color * textureLod(u_font, v_local / vec2(textureSize(u_font, 0)), 0.0);
    } else if (v_shape.w > 1.5) {
        float z = max(u_zoom, 0.5);
        if (mod(v_shape.x, 2.5 * z) > 1.5 * z) {
            discard;
        }
        o_color = v_color;
    } else if (v_shape.w > 0.5) {
        float d = length(v_local);
        float r = v_shape.x;
        float a;
        if (v_shape.z > 0.5) {
            a = clamp((r - d) / f + 0.5, 0.0, 1.0);
        } else if (v_shape.y < f) {
            a = clamp(1.0 - abs(d - r - 0.5 * v_shape.y) / f, 0.0, 1.0) * v_shape.y / f;
        } else {
            a = clamp((d - r) / f + 0.5, 0.0, 1.0) * clamp((r + v_shape.y - d) / f + 0.5, 0.0, 1.0);
        }
        o_color = v_color * a;
    } else {
        o_color = v_color;
    }
}
";

const UNIFORMS: [&str; 7] = ["u_origin", "u_zoom", "u_ppp", "u_viewport", "u_pal", "u_dark", "u_font"];

/// A size as OpenGL takes it.
fn gl_size(bytes: usize) -> Result<i32, String> {
    i32::try_from(bytes).map_err(|_| format!("a page of {bytes} bytes"))
}

/// Forgets the errors left by other drawing (egui looks for them in debug builds only); a lost
/// context reports errors without end.
fn clear_errors(gl: &glow::Context) {
    for _ in 0..8 {
        // SAFETY: a plain OpenGL call on the context egui paints with, on its thread.
        if unsafe { gl.get_error() } == glow::NO_ERROR {
            break;
        }
    }
}

fn error_of(gl: &glow::Context) -> Result<(), String> {
    // SAFETY: as in `clear_errors`.
    match unsafe { gl.get_error() } {
        glow::NO_ERROR => Ok(()),
        e => Err(format!("GL error {e:#x}")),
    }
}

fn new_program(gl: &glow::Context) -> Result<glow::Program, String> {
    let version = egui_glow::ShaderVersion::get(gl);
    if !version.is_new_shader_interface() {
        return Err(format!("needs OpenGL 3 or WebGL 2, has {version:?}"));
    }
    let prefix = format!("{}{}", version.version_declaration(), if version.is_embedded() { "precision highp float;\nprecision highp int;\n" } else { "" });
    // SAFETY: plain OpenGL calls on the context egui paints with, on its thread.
    unsafe {
        let program = gl.create_program()?;
        for (kind, src) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, FRAGMENT)] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, &format!("{prefix}{src}"));
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(format!("shader: {}", gl.get_shader_info_log(shader)));
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        for (i, name) in ["a_pos", "a_normal", "a_size", "a_ink", "a_kind", "a_uv"].iter().enumerate() {
            gl.bind_attrib_location(program, i as u32, name);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(format!("program: {}", gl.get_program_info_log(program)));
        }
        Ok(program)
    }
}

/// The vertex array of a page with its buffers, still empty.
fn new_buffers(gl: &glow::Context) -> Result<Names, String> {
    // SAFETY: plain OpenGL calls on the context egui paints with, on its thread.
    unsafe {
        let names = Names { vao: gl.create_vertex_array()?, vbo: gl.create_buffer()?, ibo: gl.create_buffer()? };
        gl.bind_vertex_array(Some(names.vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(names.vbo));
        let stride = size_of::<Vertex>() as i32;
        for (i, size, offset) in [(0, 2, 0), (1, 2, 8), (2, 3, 16)] {
            gl.enable_vertex_attrib_array(i);
            gl.vertex_attrib_pointer_f32(i, size, glow::FLOAT, false, stride, offset);
        }
        for (i, offset) in [(3, 28), (4, 32)] {
            gl.enable_vertex_attrib_array(i);
            gl.vertex_attrib_pointer_i32(i, 1, glow::UNSIGNED_INT, stride, offset);
        }
        gl.enable_vertex_attrib_array(5);
        gl.vertex_attrib_pointer_i32(5, 2, glow::UNSIGNED_SHORT, stride, 36);
        // The vertex array keeps the index buffer.
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(names.ibo));
        gl.bind_vertex_array(None);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        Ok(names)
    }
}

/// Draws the index `ranges` of a page.
fn paint(gl: &glow::Context, program: glow::Program, vao: glow::VertexArray, info: &egui::PaintCallbackInfo, ranges: &[Range<u32>], u: &Uniforms, font: Option<glow::Texture>) -> Result<(), String> {
    let font = font.ok_or("no font texture")?;
    let vp = info.viewport_in_pixels();
    clear_errors(gl);
    // SAFETY: plain OpenGL calls on the context egui paints with, on its thread; egui sets its
    // state again after the callback (viewport, scissor and premultiplied blending stay its own).
    unsafe {
        gl.bind_vertex_array(Some(vao));
        gl.use_program(Some(program));
        let at = |i: usize| gl.get_uniform_location(program, UNIFORMS[i]);
        gl.uniform_2_f32(at(0).as_ref(), u.origin.x, u.origin.y);
        gl.uniform_1_f32(at(1).as_ref(), u.zoom);
        gl.uniform_1_f32(at(2).as_ref(), info.pixels_per_point);
        gl.uniform_4_f32(at(3).as_ref(), vp.left_px as f32, vp.top_px as f32, vp.width_px.max(1) as f32, vp.height_px.max(1) as f32);
        gl.uniform_4_f32_slice(at(4).as_ref(), u.palette.as_flattened());
        gl.uniform_1_f32(at(5).as_ref(), if u.dark { 1.0 } else { 0.0 });
        gl.uniform_1_i32(at(6).as_ref(), 0);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(font));
        for r in ranges {
            gl.draw_elements(glow::TRIANGLES, (r.end - r.start) as i32, glow::UNSIGNED_INT, (r.start * 4) as i32);
        }
        gl.bind_vertex_array(None);
    }
    error_of(gl)
}

/// Keeps the roles and flags the shader reads by number in step with the scene's.
const _: () = assert!(role::CIRCLE == 8 && role::EDGE == 7 && flag::FILLED == 32 && flag::DASHED == 64 && flag::CAP_START == 8 && flag::CAP_END == 16);
const _: () = assert!(role::TEXT == 9 && flag::ROUND == 128 && flag::COLORED == 256 && crate::editor::SMALLEST_TEXT == 3.0 && std::mem::offset_of!(Vertex, uv) == 36);

#[cfg(test)]
mod tests;
