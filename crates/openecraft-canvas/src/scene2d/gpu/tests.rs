use super::*;
use crate::editor::Palette;
use crate::scene2d::{Owner, SceneBuilder};
use egui::Color32;
use openecraft_core::analysis::Analysis;
use openecraft_core::geom::{p, P};
use openecraft_core::index::Index;
use openecraft_core::model::*;
use openecraft_core::render::{self, Draw, Ink, Opts};

fn record(prj: &Project, prev: Option<&Scene>) -> Scene {
    let (idx, an) = (Index::build(prj), Analysis::build(prj));
    let mut b = SceneBuilder::default();
    render::draw_page_with_core_labels(&mut b, prj, &idx, &an, 0, &Opts { screen: true, ..Default::default() }, (&[], &Default::default()));
    b.finish(prev)
}

/// Two symbols and a wire.
fn sample() -> Project {
    let mut prj = Project::default();
    let pg = &mut prj.pages[0];
    for (i, x) in [60.0, 160.0].into_iter().enumerate() {
        pg.symbols.push(SymbolInst { id: 10 + i as u64, sym: "coil".into(), pos: p(x, 100.0), tag: format!("-K{i}"), ..Default::default() });
    }
    pg.wires.push(Wire { id: 20, a: p(20.0, 40.0), b: p(300.0, 40.0), ..Default::default() });
    prj.fix_next_id();
    prj
}

fn total(s: &Scene) -> usize {
    s.chunks.iter().map(|c| bytes(&c.geometry)).sum()
}

#[test]
fn a_pan_sends_nothing_and_an_edit_only_the_changed_chunk() {
    let mut prj = sample();
    let mut buf = PageBuffer::default();
    let a = record(&prj, None);
    assert_eq!(buf.update(&a), total(&a), "the first frame sends the page");
    // A pan or zoom records the same chunks: their geometry is kept, nothing is sent.
    let b = record(&prj, Some(&a));
    assert_eq!(buf.update(&b), 0);
    assert_eq!(buf.plan(&b), buf.plan(&a));
    // A symbol moved: its chunk is rewritten where it was.
    let len = buf.vertices.len();
    prj.pages[0].symbols[1].pos = p(180.0, 120.0);
    let c = record(&prj, Some(&b));
    let moved = c.chunks.iter().find(|ch| ch.key.owner == Owner::Symbol(11)).expect("the symbol's chunk");
    assert_eq!(buf.update(&c), bytes(&moved.geometry));
    assert_eq!(buf.vertices.len(), len, "rewritten in place");
}

#[test]
fn a_kept_scene_is_taken_once() {
    let (gpu, mut card, mut prj) = (PageGpu::default(), CardPage::default(), sample());
    let mut s = record(&prj, None);
    let first = gpu.prepare(&mut card, &mut s).unwrap();
    let steps = card.steps.clone();
    assert!(first.bytes > 0 && !steps.is_empty());
    assert_eq!(card.geometry_bytes(), total(&s));
    assert_eq!(gpu.prepare(&mut card, &mut s), Some(SceneStats { bytes: 0, ..first }), "nothing sent");
    assert_eq!(card.steps, steps, "drawn the same");
    prj.pages[0].symbols[1].pos.x += 10.0;
    let mut moved = record(&prj, Some(&s));
    assert!(gpu.prepare(&mut card, &mut moved).unwrap().bytes > 0);
}

#[test]
fn the_buffer_holds_the_scene_as_drawn() {
    let s = record(&sample(), None);
    let mut buf = PageBuffer::default();
    buf.update(&s);
    let mut want = Vec::new();
    let mut got = Vec::new();
    for step in buf.plan(&s) {
        if let Step::Draw(ranges) = step {
            for r in ranges {
                got.extend(buf.indices[r.start as usize..r.end as usize].iter().map(|i| buf.vertices[*i as usize]));
            }
        }
    }
    for c in &s.chunks {
        for piece in &c.geometry.pieces {
            if let Some(r) = indices_of(piece) {
                want.extend(c.geometry.indices[r.start as usize..r.end as usize].iter().map(|i| c.geometry.vertices[*i as usize]));
            }
        }
    }
    assert_eq!(got, want);
}

#[test]
fn contiguous_pieces_are_one_draw_call_and_pictures_split_them() {
    let mut b = SceneBuilder::default();
    b.line(p(0.0, 0.0), p(10.0, 0.0), 0.25, Ink::Line, false);
    b.line(p(0.0, 5.0), p(10.0, 5.0), 0.25, Ink::Line, true);
    b.item(Some(1));
    b.circle(p(5.0, 5.0), 2.0, 0.25, Ink::Line, false);
    b.image(&ImageItem::default());
    b.poly(&[p(0.0, 0.0), p(5.0, 0.0), p(5.0, 5.0)], true, 0.0, Ink::Fill, true);
    let s = b.finish(None);
    let mut buf = PageBuffer::default();
    buf.update(&s);
    let steps = buf.plan(&s);
    assert_eq!(steps.len(), 3, "{steps:?}");
    let Step::Draw(first) = &steps[0] else { panic!("{steps:?}") };
    assert_eq!(first.len(), 1, "the lines and the circle are one call");
    assert_eq!(steps[1], Step::Painter(1, 1));
    assert!(matches!(&steps[2], Step::Draw(r) if r.len() == 1));
}

#[test]
fn texts_are_drawn_in_the_calls_of_the_lines() {
    let mut b = SceneBuilder::default();
    b.line(p(0.0, 0.0), p(10.0, 0.0), 0.25, Ink::Line, false);
    b.text(p(5.0, 5.0), "A", 5.0, openecraft_core::symbols::Anchor::Left, VAnchor::Bottom, Ink::Text);
    b.item(Some(1));
    b.line(p(0.0, 5.0), p(10.0, 5.0), 0.25, Ink::Line, false);
    let mut s = b.finish(None);
    let without = total(&s);
    let pal = Palette::with_sheet(false, crate::env::Sheet::White);
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
    egui::Context::default().run_ui(input, |ui| {
        let view = crate::scene2d::View::of(ui.painter(), egui::Pos2::ZERO, 2.0, &pal);
        s.lay_out(&mut Default::default(), ui.painter(), &view);
    }).textures_delta.clear();
    let mut buf = PageBuffer::default();
    // One letter: four vertices and six indices.
    assert_eq!(buf.update(&s), without + 4 * size_of::<Vertex>() + 6 * 4);
    let steps = buf.plan(&s);
    assert!(matches!(steps.as_slice(), [Step::Draw(r)] if r.len() == 1), "{steps:?}");
}

/// Items 1 to `n`, each a line.
fn lines(n: u64) -> Scene {
    let mut b = SceneBuilder::default();
    for id in 1..=n {
        b.item(Some(id));
        b.line(p(0.0, id as f32), p(10.0, id as f32), 0.25, Ink::Line, false);
    }
    b.finish(None)
}

#[test]
fn the_buffer_is_compacted_when_a_quarter_is_unused() {
    let mut buf = PageBuffer::default();
    buf.update(&lines(8));
    buf.take_pending();
    // Two of eight gone: a quarter, kept.
    let six = lines(6);
    buf.update(&six);
    assert!(!buf.full);
    // Three of eight gone: compacted and sent again whole.
    let five = lines(5);
    assert_eq!(buf.update(&five), total(&five));
    assert!(buf.full);
    assert_eq!(buf.vertices.len() * size_of::<Vertex>() + buf.indices.len() * 4, total(&five));
}

#[test]
fn vertices_are_sent_as_the_shader_reads_them() {
    let v = Vertex { pos: [1.0, 2.0], normal: [0.0, 1.0], width: 0.5, radius: 3.0, detail: 0.0, ink: ink_code_of(Ink::Wire), role: role::OUT_L, flags: flag::DASHED, uv: [7, 300] };
    let b = vertex_bytes(&[v, v]);
    assert_eq!(b.len(), 2 * size_of::<Vertex>());
    assert_eq!(&b[16..20], &0.5f32.to_le_bytes());
    assert_eq!(b[36..40], [7, 0, 44, 1]);
    assert_eq!(u32::from_le_bytes(b[32..36].try_into().unwrap()), u32::from(role::OUT_L) | u32::from(flag::DASHED) << 16);
}

/// Seen on a real card: unrounded, a horizontal or vertical dashed line was two pixels wide and half as dark.
#[test]
fn a_dashed_line_along_an_axis_is_rounded_to_pixels_across_it() {
    let flags = |b: P| {
        let mut s = SceneBuilder::default();
        s.line(p(1.0, 2.0), b, 0.25, Ink::Line, true);
        let mut v: Vec<u16> = s.finish(None).chunks[0].geometry.vertices.iter().map(|v| v.flags & !(flag::CAP_START | flag::CAP_END)).collect();
        v.dedup();
        v
    };
    assert_eq!(flags(p(30.0, 2.0)), [flag::DASHED | flag::SNAP_Y]);
    assert_eq!(flags(p(1.0, 30.0)), [flag::DASHED | flag::SNAP_X]);
    assert_eq!(flags(p(30.0, 30.0)), [flag::DASHED]);
}

fn ink_code_of(ink: Ink) -> u32 {
    crate::scene2d::ink_code(ink)
}

#[test]
fn the_palette_uniform_follows_the_ink_codes() {
    let pal = Palette::with_sheet(true, crate::env::Sheet::DarkGrey);
    let (u, dark) = palette_uniform(&pal);
    assert!(dark);
    assert_eq!(u[ink_code_of(Ink::Line) as usize], pal.line.to_array().map(|c| f32::from(c) / 255.0), "the dark rule falls back to index 0");
    assert_eq!(u[ink_code_of(Ink::Wire) as usize], pal.wire.to_array().map(|c| f32::from(c) / 255.0));
    assert_eq!(u[ink_code_of(Ink::Paper) as usize][0], f32::from(pal.paper.r()) / 255.0);
    assert_ne!(pal.paper, Color32::TRANSPARENT);
}

/// The shader dims the colours on a light sheet with the last ink of the palette, as `Palette::ink` does.
#[test]
fn the_shader_dims_colours_with_the_paper() {
    let pal = Palette::with_sheet(false, crate::env::Sheet::LightGrey);
    let (u, dark) = palette_uniform(&pal);
    assert!(!dark && VERTEX.contains("u_pal[13].rgb") && ink_code_of(Ink::Paper) == 13);
    let ink = pal.ink(Ink::Color([235, 205, 0])).to_array();
    for (k, c) in [235.0f32, 205.0, 0.0].into_iter().enumerate() {
        assert!((c * u[13][k] - f32::from(ink[k])).abs() <= 0.51, "{k}");
    }
}

#[test]
fn the_setting_decides_unless_the_variable_says_otherwise() {
    for setting in [false, true] {
        assert_eq!(overridden(None, setting), setting);
        assert_eq!(overridden(Some(""), setting), setting);
        assert!(overridden(Some("1"), setting));
        assert!(!overridden(Some("0"), setting));
    }
}

#[test]
fn a_renderer_that_failed_draws_nothing_in_any_editor() {
    let (gpu, mut card, mut s) = (PageGpu::default(), CardPage::default(), record(&sample(), None));
    let clone = gpu.clone();
    clone.fail();
    assert!(gpu.failed() && gpu.same(&clone) && !gpu.same(&PageGpu::default()));
    assert_eq!(gpu.prepare(&mut card, &mut s), None);
}

/// A graphics card in memory: the buffers alive with what was sent to them, and what it refuses.
#[derive(Default)]
struct FakeCard {
    names: u32,
    arrays: std::collections::HashSet<u32>,
    buffers: HashMap<u32, Vec<u8>>,
    vertex_buffer: u32,
    array: u32,
    /// The index buffer of each vertex array.
    index_buffers: HashMap<u32, u32>,
    programs: usize,
    /// The bytes sent, and how often buffers were made at a new size.
    sent: usize,
    sized: usize,
    bad_shader: bool,
    no_memory: bool,
    error: u32,
}

impl FakeCard {
    fn bound(&mut self, target: u32) -> &mut Vec<u8> {
        let name = if target == glow::ARRAY_BUFFER { self.vertex_buffer } else { self.index_buffers[&self.array] };
        self.buffers.get_mut(&name).expect("a buffer alive")
    }

    /// The vertices and indices of `page` as the card has them.
    fn holds(page: &CardPage) -> (Vec<u8>, Vec<u8>) {
        let n = page.card.as_ref().expect("sent").names;
        let (vao, vbo) = (n.vao.0.get(), n.vbo.0.get());
        card(|c| {
            assert!(c.arrays.contains(&vao) && c.index_buffers[&vao] == n.ibo.0.get());
            (c.buffers[&vbo].clone(), c.buffers[&n.ibo.0.get()].clone())
        })
    }
}

thread_local!(static CARD: std::cell::RefCell<FakeCard> = Default::default());

fn card<T>(f: impl FnOnce(&mut FakeCard) -> T) -> T {
    CARD.with(|c| f(&mut c.borrow_mut()))
}

/// OpenGL 3.3 on the [`FakeCard`] of the test's thread.
fn fake_gl() -> Arc<glow::Context> {
    use std::ffi::{c_char, c_void};
    extern "system" fn nothing() -> usize {
        0
    }
    extern "system" fn get_string(_: u32) -> *const c_char {
        c"3.3.0".as_ptr()
    }
    extern "system" fn get_integer(_: u32, out: *mut i32) {
        // SAFETY: glow passes a place for one number, as do the calls below.
        unsafe { *out = 0 }
    }
    extern "system" fn get_error() -> u32 {
        card(|c| std::mem::take(&mut c.error))
    }
    extern "system" fn status(_: u32, what: u32, out: *mut i32) {
        let ok = what == glow::LINK_STATUS || (what == glow::COMPILE_STATUS && !card(|c| c.bad_shader));
        unsafe { *out = i32::from(ok) }
    }
    extern "system" fn create_program() -> u32 {
        card(|c| {
            c.programs += 1;
            1
        })
    }
    extern "system" fn create_shader(_: u32) -> u32 {
        1
    }
    extern "system" fn new_arrays(_: i32, out: *mut u32) {
        card(|c| {
            c.names += 1;
            c.arrays.insert(c.names);
            unsafe { *out = c.names }
        });
    }
    extern "system" fn new_buffers(_: i32, out: *mut u32) {
        card(|c| {
            c.names += 1;
            c.buffers.insert(c.names, Vec::new());
            unsafe { *out = c.names }
        });
    }
    extern "system" fn delete_arrays(_: i32, name: *const u32) {
        assert!(card(|c| c.arrays.remove(&unsafe { *name })), "deleted once");
    }
    extern "system" fn delete_buffers(_: i32, name: *const u32) {
        assert!(card(|c| c.buffers.remove(&unsafe { *name })).is_some(), "deleted once");
    }
    extern "system" fn bind_array(name: u32) {
        card(|c| c.array = name);
    }
    extern "system" fn bind_buffer(target: u32, name: u32) {
        card(|c| {
            if target == glow::ARRAY_BUFFER {
                c.vertex_buffer = name;
            } else {
                c.index_buffers.insert(c.array, name);
            }
        });
    }
    extern "system" fn buffer_data(target: u32, size: isize, _: *const c_void, _: u32) {
        card(|c| {
            c.sized += 1;
            if c.no_memory {
                c.error = glow::OUT_OF_MEMORY;
            } else {
                *c.bound(target) = vec![0; size as usize];
            }
        });
    }
    extern "system" fn buffer_sub_data(target: u32, at: isize, size: isize, data: *const c_void) {
        // SAFETY: glow passes a slice of `size` bytes.
        let data = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), size as usize) };
        card(|c| {
            c.sent += data.len();
            if !c.no_memory {
                c.bound(target)[at as usize..at as usize + data.len()].copy_from_slice(data);
            }
        });
    }
    let load = |name: &str| match name {
        "glGetString" => get_string as *const c_void,
        "glGetIntegerv" => get_integer as *const c_void,
        "glGetError" => get_error as *const c_void,
        "glGetShaderiv" | "glGetProgramiv" => status as *const c_void,
        "glCreateProgram" => create_program as *const c_void,
        "glCreateShader" => create_shader as *const c_void,
        "glGenVertexArrays" => new_arrays as *const c_void,
        "glGenBuffers" => new_buffers as *const c_void,
        "glDeleteVertexArrays" => delete_arrays as *const c_void,
        "glDeleteBuffers" => delete_buffers as *const c_void,
        "glBindVertexArray" => bind_array as *const c_void,
        "glBindBuffer" => bind_buffer as *const c_void,
        "glBufferData" => buffer_data as *const c_void,
        "glBufferSubData" => buffer_sub_data as *const c_void,
        _ => nothing as *const c_void,
    };
    // SAFETY: every function has the arguments OpenGL gives it; the others are called for nothing.
    Arc::new(unsafe { glow::Context::from_loader_function(load) })
}

#[test]
fn the_card_holds_the_page_after_every_edit_and_is_sent_only_what_changed() {
    let (gpu, mut page, mut prj) = (PageGpu::new(&fake_gl()), CardPage::default(), sample());
    let mut s = record(&prj, None);
    let holds_all = |page: &CardPage| {
        let (v, i) = FakeCard::holds(page);
        assert!(v.starts_with(&vertex_bytes(&page.buffer.vertices)) && i.starts_with(&index_bytes(&page.buffer.indices)));
        assert_eq!(v.len() + i.len(), size_of_buffers(page.room.0, page.room.1));
    };
    gpu.prepare(&mut page, &mut s).unwrap();
    assert_eq!(card(|c| (c.sent, c.sized)), (total(&s), 2), "at its size");
    holds_all(&page);
    gpu.prepare(&mut page, &mut s).unwrap();
    assert_eq!(card(|c| c.sent), total(&s), "a pan sends nothing");
    prj.pages[0].symbols[1].pos.x += 10.0;
    s = record(&prj, Some(&s));
    let moved = gpu.prepare(&mut page, &mut s).unwrap().bytes;
    assert_eq!(card(|c| (c.sent, c.sized)), (total(&s) + moved, 2), "in place");
    holds_all(&page);
    // More than there is room for, then a few in the room it grew to.
    for id in 30..33 {
        prj.pages[0].wires.push(Wire { id, a: p(20.0, id as f32), b: p(300.0, id as f32), ..Default::default() });
        s = record(&prj, Some(&s));
        gpu.prepare(&mut page, &mut s).unwrap();
        holds_all(&page);
    }
    assert_eq!(card(|c| (c.sized, c.programs)), (4, 1), "grown once");
}

#[test]
fn the_buffers_of_a_page_are_deleted_once_nothing_draws_it() {
    let gl = fake_gl();
    let (gpu, mut page, mut s) = (PageGpu::new(&gl), CardPage::default(), record(&sample(), None));
    let mut other = CardPage::default();
    gpu.prepare(&mut page, &mut s).unwrap();
    s.changed = true;
    gpu.clone().prepare(&mut other, &mut s).unwrap();
    let u = Uniforms { origin: egui::Pos2::ZERO, zoom: 1.0, palette: [[0.0; 4]; 14], dark: true };
    let shape = gpu.shape(&egui::Context::default(), &page, Rect::EVERYTHING, vec![0..3, 6..9], u);
    let alive = || card(|c| (c.arrays.len(), c.buffers.len()));
    drop(page);
    gpu.free_dropped();
    assert_eq!(alive(), (2, 4), "a frame still draws it");
    drop(shape);
    assert_eq!(alive(), (2, 4), "not where the context may not be current");
    gpu.free_dropped();
    assert_eq!(alive(), (1, 2), "the other page stays");
    drop(other);
    gpu.free_dropped();
    assert_eq!(alive(), (0, 0));
}

#[test]
fn a_shader_or_a_buffer_the_card_refuses_leaves_the_page_to_the_painter() {
    for (bad_shader, no_memory) in [(true, false), (false, true)] {
        card(|c| *c = FakeCard { bad_shader, no_memory, ..Default::default() });
        let (gpu, mut page, mut s) = (PageGpu::new(&fake_gl()), CardPage::default(), record(&sample(), None));
        assert!(gpu.prepare(&mut page, &mut s).is_none() && gpu.failed());
        let tried = card(|c| (c.programs, c.sized));
        s.changed = true;
        assert!(gpu.prepare(&mut page, &mut s).is_none());
        assert_eq!(card(|c| (c.programs, c.sized)), tried, "not tried again");
    }
    // An error other drawing left is not the page's.
    card(|c| *c = FakeCard { error: glow::INVALID_ENUM, ..Default::default() });
    let (gpu, mut page, mut s) = (PageGpu::new(&fake_gl()), CardPage::default(), record(&sample(), None));
    assert!(gpu.prepare(&mut page, &mut s).is_some());
}
