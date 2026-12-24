//! The graphics card renderer of a page scene (roadmap 1.4, plan step 3): the vertices of every
//! chunk in one buffer of the page ([`PageBuffer`]) that stays on the card between frames, a
//! range per chunk; a changed chunk is rewritten in place when it fits, otherwise appended, and
//! the buffer is compacted when a quarter of it is unused. [`PageBuffer::plan`] turns the scene
//! into draw calls, contiguous ranges joined, with the pictures between them left to the painter.
//! One shader program, the twin of [`super::View::vertex`], places the vertices by the view and the
//! palette (uniforms) and takes the glyphs from egui's font texture: a pan or zoom sends no geometry
//! but texts laid out ([`super::texts`]). Drawn through an
//! `egui_glow::CallbackFn` as `panel_ui/gpu3d.rs`; off unless `OEC_GPU_PAGES=1` ([`from_env`]).

use super::texts::LaidOut;
use super::{flag, role, Geometry, Key, Piece, Scene, Vertex};
use crate::editor::Palette;
use egui::Rect;
use glow::HasContext;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Mutex, OnceLock};

/// Whether the editor draws its pages with the graphics card: `OEC_GPU_PAGES=1` when it starts.
pub fn from_env() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("OEC_GPU_PAGES").is_ok_and(|v| v == "1"))
}

/// Where a chunk lies in the buffer: its geometry, first vertex and index, and the room it has.
#[derive(Debug)]
struct Slot {
    geometry: Arc<Geometry>,
    vertex: u32,
    index: u32,
    vertex_room: u32,
    index_room: u32,
}

/// The vertices and indices of a page as the graphics card holds them, and what of them it
/// has not been sent yet.
#[derive(Debug, Default)]
pub struct PageBuffer {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    slots: HashMap<Key, Slot>,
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

impl PageBuffer {
    /// Takes the chunks of `scene`; returns the bytes it changed, to be sent.
    pub fn update(&mut self, scene: &Scene) -> usize {
        self.written = 0;
        let keys: std::collections::HashSet<Key> = scene.chunks.iter().map(|c| c.key).collect();
        let gone: Vec<Key> = self.slots.keys().filter(|k| !keys.contains(k)).copied().collect();
        for k in gone {
            self.slots.remove(&k);
        }
        for c in &scene.chunks {
            let g = &c.geometry;
            let (nv, ni) = (g.vertices.len() as u32, g.indices.len() as u32);
            match self.slots.get(&c.key) {
                Some(s) if Arc::ptr_eq(&s.geometry, g) => continue,
                Some(s) if nv <= s.vertex_room && ni <= s.index_room => {
                    let (v, i) = (s.vertex, s.index);
                    self.write(v, i, g);
                    self.slots.get_mut(&c.key).expect("a slot").geometry = Arc::clone(g);
                }
                _ => {
                    let (v, i) = (self.vertices.len() as u32, self.indices.len() as u32);
                    self.vertices.extend_from_slice(&g.vertices);
                    self.indices.extend(g.indices.iter().map(|x| x + v));
                    self.written += bytes(g);
                    join(&mut self.dirty_vertices, v as usize..self.vertices.len());
                    join(&mut self.dirty_indices, i as usize..self.indices.len());
                    self.slots.insert(c.key, Slot { geometry: Arc::clone(g), vertex: v, index: i, vertex_room: nv, index_room: ni });
                }
            }
        }
        let used: usize = scene.chunks.iter().map(|c| c.geometry.vertices.len()).sum();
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
        for (ci, c) in scene.chunks.iter().enumerate() {
            let Some(slot) = self.slots.get(&c.key) else { continue };
            for piece in &c.geometry.pieces {
                match indices_of(piece) {
                    Some(r) => {
                        let r = slot.index + r.start..slot.index + r.end;
                        match ranges.last_mut() {
                            Some(last) if last.end == r.start => last.end = r.end,
                            _ => ranges.push(r),
                        }
                    }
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

/// The buffer and the renderer shared with the paint callbacks; `failed` once it could not draw.
#[derive(Default)]
struct Shared {
    buffer: PageBuffer,
    /// What draws the scene taken last, and its cost.
    steps: Vec<Step>,
    calls: SceneStats,
    renderer: Option<Renderer>,
    failed: bool,
}

/// The graphics card renderer of the pages of an editor.
#[derive(Clone, Default)]
pub struct PageGpu {
    shared: Arc<Mutex<Shared>>,
}

impl PageGpu {
    /// The graphics card cannot draw the pages (no OpenGL 3 / WebGL 2, or an error).
    pub fn failed(&self) -> bool {
        self.shared.lock().map(|s| s.failed).unwrap_or(true)
    }

    /// Marks the renderer as failed, as a GL error does.
    pub fn fail(&self) {
        if let Ok(mut s) = self.shared.lock() {
            s.failed = true;
        }
    }

    /// Takes `scene` into the page buffer if it changed; the steps that draw it and what the frame costs.
    pub fn prepare(&self, scene: &mut Scene) -> (Vec<Step>, SceneStats) {
        let Ok(mut s) = self.shared.lock() else { return (Vec::new(), SceneStats::default()) };
        let mut bytes = 0;
        if std::mem::take(&mut scene.changed) {
            bytes = s.buffer.update(scene);
            s.steps = s.buffer.plan(scene);
            let draw_calls = s.steps.iter().map(|st| if let Step::Draw(r) = st { r.len() } else { 0 }).sum();
            let painter_calls = s.steps.iter().filter(|st| matches!(st, Step::Painter(..))).count();
            s.calls = SceneStats { draw_calls, painter_calls, ..Default::default() };
        }
        (s.steps.clone(), SceneStats { bytes, ..s.calls })
    }

    /// A shape that draws the index `ranges` of the page buffer into `rect`.
    pub fn shape(&self, ctx: &egui::Context, rect: Rect, ranges: Vec<Range<u32>>, u: Uniforms) -> egui::Shape {
        let shared = self.shared.clone();
        let ctx = ctx.clone();
        let callback = egui_glow::CallbackFn::new(move |info, painter| {
            let Ok(mut s) = shared.lock() else { return };
            if s.failed {
                return;
            }
            if s.renderer.is_none() {
                match Renderer::new(painter.gl()) {
                    Ok(r) => s.renderer = Some(r),
                    Err(e) => {
                        log::warn!("pages on the processor: {e}");
                        s.failed = true;
                        ctx.request_repaint();
                        return;
                    }
                }
            }
            let Shared { buffer, renderer, .. } = &mut *s;
            let font = painter.texture(egui::TextureId::default());
            let painted = renderer.as_mut().map(|r| r.paint(painter.gl(), &info, buffer, &ranges, &u, font));
            if let Some(Err(e)) = painted {
                log::warn!("pages on the processor: {e}");
                s.failed = true;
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
    return vec4(rgb / 255.0, 1.0);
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

/// The program, the vertex array and the buffers of the page on the card, and their sizes.
struct Renderer {
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    /// Vertices and indices the buffers on the card have room for.
    room: (usize, usize),
}

impl Renderer {
    fn new(gl: &glow::Context) -> Result<Renderer, String> {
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
                    return Err(gl.get_shader_info_log(shader));
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            for (i, name) in ["a_pos", "a_normal", "a_size", "a_ink", "a_kind", "a_uv"].iter().enumerate() {
                gl.bind_attrib_location(program, i as u32, name);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            let (vao, vbo) = (gl.create_vertex_array()?, gl.create_buffer()?);
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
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
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(gl.create_buffer()?));
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            Ok(Renderer { program, vao, vbo, room: (0, 0) })
        }
    }

    /// Sends what changed of the page buffer; buffers that became too small grow by half and
    /// take all of it.
    fn send(&mut self, gl: &glow::Context, buffer: &mut PageBuffer) {
        let (full, v, i) = buffer.take_pending();
        let (nv, ni) = (buffer.vertices.len(), buffer.indices.len());
        let grow = nv > self.room.0 || ni > self.room.1;
        // SAFETY: plain OpenGL calls on the context egui paints with; the bound vertex array
        // holds the index buffer.
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            if grow {
                self.room = (nv + nv / 2, ni + ni / 2);
                gl.buffer_data_size(glow::ARRAY_BUFFER, (self.room.0 * size_of::<Vertex>()) as i32, glow::DYNAMIC_DRAW);
                gl.buffer_data_size(glow::ELEMENT_ARRAY_BUFFER, (self.room.1 * 4) as i32, glow::DYNAMIC_DRAW);
            }
            let (v, i) = if full || grow { (Some(0..nv), Some(0..ni)) } else { (v, i) };
            if let Some(r) = v.filter(|r| !r.is_empty()) {
                gl.buffer_sub_data_u8_slice(glow::ARRAY_BUFFER, (r.start * size_of::<Vertex>()) as i32, &vertex_bytes(&buffer.vertices[r]));
            }
            if let Some(r) = i.filter(|r| !r.is_empty()) {
                gl.buffer_sub_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, (r.start * 4) as i32, &index_bytes(&buffer.indices[r]));
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
        }
    }

    fn paint(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo, buffer: &mut PageBuffer, ranges: &[Range<u32>], u: &Uniforms, font: Option<glow::Texture>) -> Result<(), String> {
        let font = font.ok_or("no font texture")?;
        let vp = info.viewport_in_pixels();
        // SAFETY: plain OpenGL calls on the context egui paints with, on its thread; egui sets its
        // state again after the callback (viewport, scissor and premultiplied blending stay its own).
        unsafe {
            // An error left by other drawing (egui looks for them in debug builds only) is not the
            // page's; a lost context reports errors without end.
            for _ in 0..8 {
                if gl.get_error() == glow::NO_ERROR {
                    break;
                }
            }
            gl.bind_vertex_array(Some(self.vao));
            self.send(gl, buffer);
            gl.use_program(Some(self.program));
            let at = |i: usize| gl.get_uniform_location(self.program, UNIFORMS[i]);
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
            match gl.get_error() {
                glow::NO_ERROR => Ok(()),
                e => Err(format!("GL error {e:#x}")),
            }
        }
    }
}

/// Keeps the roles and flags the shader reads by number in step with the scene's.
const _: () = assert!(role::CIRCLE == 8 && role::EDGE == 7 && flag::FILLED == 32 && flag::DASHED == 64 && flag::CAP_START == 8 && flag::CAP_END == 16);
const _: () = assert!(role::TEXT == 9 && flag::ROUND == 128 && flag::COLORED == 256 && crate::editor::SMALLEST_TEXT == 3.0 && std::mem::offset_of!(Vertex, uv) == 36);

#[cfg(test)]
mod tests;
