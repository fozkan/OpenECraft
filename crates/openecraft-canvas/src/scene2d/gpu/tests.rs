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
    let (gpu, mut prj) = (PageGpu::default(), sample());
    let mut s = record(&prj, None);
    let (steps, first) = gpu.prepare(&mut s);
    assert!(first.bytes > 0 && !steps.is_empty());
    assert_eq!(gpu.prepare(&mut s), (steps, SceneStats { bytes: 0, ..first }), "drawn the same, nothing sent");
    prj.pages[0].symbols[1].pos.x += 10.0;
    let mut moved = record(&prj, Some(&s));
    assert!(gpu.prepare(&mut moved).1.bytes > 0);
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
    let pal = Palette::with_sheet(false, false);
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
    let pal = Palette::with_sheet(true, true);
    let (u, dark) = palette_uniform(&pal);
    assert!(dark);
    assert_eq!(u[ink_code_of(Ink::Line) as usize], pal.line.to_array().map(|c| f32::from(c) / 255.0), "the dark rule falls back to index 0");
    assert_eq!(u[ink_code_of(Ink::Wire) as usize], pal.wire.to_array().map(|c| f32::from(c) / 255.0));
    assert_eq!(u[ink_code_of(Ink::Paper) as usize][0], f32::from(pal.paper.r()) / 255.0);
    assert_ne!(pal.paper, Color32::TRANSPARENT);
}

#[test]
fn from_env_is_off_without_the_variable() {
    if std::env::var("OEC_GPU_PAGES").is_err() {
        assert!(!from_env());
    }
}
