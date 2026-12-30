use super::*;
use crate::editor::Palette;
use crate::scene2d::{Geometry, SceneBuilder};
use egui::{vec2, RawInput, ViewportBuilder, ViewportId, ViewportInfo};
use openecraft_core::geom::p;
use openecraft_core::model::VAnchor;
use openecraft_core::render::Draw;
use openecraft_core::symbols::Anchor;

const SECOND: &str = "second window";

/// Windows of 400 × 300 points of one egui context, the second with 1.5 pixels per point.
struct Screen {
    ctx: egui::Context,
    time: f64,
    /// When the last frame asked for the next one.
    next: Duration,
}

impl Screen {
    fn new() -> Screen {
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        Screen { ctx, time: 0.0, next: Duration::MAX }
    }

    fn frame_of<T>(&mut self, viewport_id: ViewportId, mut f: impl FnMut(&Painter) -> T) -> T {
        self.time += 0.01;
        let second = ViewportId::from_hash_of(SECOND);
        let info = |ppp| ViewportInfo { native_pixels_per_point: Some(ppp), ..Default::default() };
        let viewports = [(ViewportId::ROOT, info(1.0)), (second, info(1.5))].into_iter().collect();
        let input = RawInput { viewport_id, viewports, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), time: Some(self.time), ..Default::default() };
        let mut out = None;
        let mut output = self.ctx.run_ui(input, |ui| {
            if viewport_id == ViewportId::ROOT {
                ui.ctx().show_viewport_deferred(second, ViewportBuilder::default(), |_, _| {});
            }
            out = Some(f(ui.painter()));
        });
        output.textures_delta.clear();
        self.next = output.viewport_output[&viewport_id].repaint_delay;
        out.expect("a frame")
    }

    fn frame<T>(&mut self, f: impl FnMut(&Painter) -> T) -> T {
        self.frame_of(ViewportId::ROOT, f)
    }
}

/// Lays out large letters until the font atlas is `full` or more.
fn fill_atlas(p: &Painter, full: f32) {
    for size in 40..400 {
        if p.fonts(|f| f.font_atlas_fill_ratio()) >= full {
            return;
        }
        let _ = p.layout_no_wrap("ABCDEFGHIJKLMNOPQRSTUVWXYZ".into(), FontId::proportional(size as f32), Color32::BLACK);
    }
    panic!("the atlas is not full");
}

#[test]
fn a_rebuild_of_the_font_atlas_is_seen_and_its_growth_is_none() {
    let mut s = Screen::new();
    let mut t = Texts::default();
    assert!(!s.frame(|p| t.atlas_rebuilt(p)), "the first frame");
    assert!(!s.frame(|p| t.atlas_rebuilt(p)));
    let size = |s: &Screen| s.ctx.fonts(|f| f.font_image_resolution());
    let small = size(&s);
    s.frame(|p| {
        t.atlas_rebuilt(p);
        fill_atlas(p, 0.4);
    });
    assert!(size(&s)[1] > small[1], "the atlas grew");
    assert!(!s.frame(|p| t.atlas_rebuilt(p)), "the glyphs stay where they were");
    // Over 80 % full: egui starts again with an empty atlas in the next pass.
    s.frame(|p| {
        t.atlas_rebuilt(p);
        fill_atlas(p, 0.81);
    });
    let full = size(&s);
    assert!(s.frame(|p| t.atlas_rebuilt(p)), "cleared when full");
    assert!(size(&s)[1] < full[1]);
    assert!(!s.frame(|p| t.atlas_rebuilt(p)));
    // Other fonts.
    let mut fonts = egui::FontDefinitions::default();
    fonts.families.get_mut(&egui::FontFamily::Proportional).expect("a family").reverse();
    s.ctx.set_fonts(fonts);
    assert!(s.frame(|p| t.atlas_rebuilt(p)), "new fonts");
}

/// Items 1, 2, … each a text at `x` mm of a size.
fn scene(items: &[(f32, f32, Ink)], prev: Option<&Scene>) -> Scene {
    let mut b = SceneBuilder::default();
    for (i, (x, size, ink)) in items.iter().enumerate() {
        b.item(Some(i as u64 + 1));
        b.text(p(*x, 50.0), "Text 1", *size, Anchor::Left, VAnchor::Bottom, *ink);
    }
    b.finish(prev)
}

/// Lays out `scene` as a window shows it `x` mm from the left at `zoom`.
fn show(p: &Painter, scene: &mut Scene, t: &mut Texts, x: f32, zoom: f32) -> LaidOut {
    let pal = Palette::with_sheet(false, crate::env::Sheet::White);
    scene.lay_out(t, p, &View::of(p, pos2(-x * zoom, 0.0), zoom, &pal))
}

fn laid(texts: usize) -> LaidOut {
    LaidOut { texts, atlas_rebuilt: false }
}

fn kept(s: &Scene) -> Vec<Arc<Geometry>> {
    s.chunks.iter().map(|c| Arc::clone(&c.geometry)).collect()
}

fn same(a: &[Arc<Geometry>], s: &Scene) -> bool {
    a.len() == s.chunks.len() && a.iter().zip(&s.chunks).all(|(g, c)| Arc::ptr_eq(g, &c.geometry))
}

#[test]
fn a_pan_lays_out_only_the_texts_that_come_near() {
    let mut w = Screen::new();
    let mut t = Texts::default();
    // 200 × 150 mm in view, and as much around it.
    let mut s = scene(&[(10.0, 5.0, Ink::Text), (3000.0, 5.0, Ink::Text)], None);
    assert!(s.chunks.iter().all(|c| c.geometry.vertices.is_empty()), "recorded, not laid out");
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 0.0, 2.0)), laid(1));
    assert!(!s.chunks[0].geometry.vertices.is_empty() && s.chunks[1].geometry.vertices.is_empty());
    let first = kept(&s);
    for x in [3.0, 40.0, 100.5] {
        assert_eq!(w.frame(|p| show(p, &mut s, &mut t, x, 2.0)), laid(0));
    }
    assert!(same(&first, &s), "nothing to send");
    // 100 mm beyond the edge: laid out before it is seen.
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 2700.0, 2.0)), laid(1));
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 2950.0, 2.0)), laid(0));
    // And back: the first text was kept.
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 0.0, 2.0)), laid(0));
    assert!(Arc::ptr_eq(&first[0], &s.chunks[0].geometry));
}

#[test]
fn texts_laid_out_for_a_kept_scene_are_sent() {
    let mut w = Screen::new();
    let (mut t, gpu, mut card) = (Texts::default(), crate::scene2d::gpu::PageGpu::default(), crate::scene2d::gpu::CardPage::default());
    let mut s = scene(&[(10.0, 5.0, Ink::Text), (3000.0, 5.0, Ink::Text)], None);
    let mut sent = |x: f32| {
        w.frame(|p| show(p, &mut s, &mut t, x, 2.0));
        gpu.prepare(&mut card, &mut s).unwrap().bytes
    };
    assert!(sent(0.0) > 0);
    assert_eq!(sent(40.0), 0);
    assert!(sent(2950.0) > 0, "the second text comes near, nothing is recorded");
}

#[test]
fn texts_away_from_the_view_are_dropped_above_the_byte_cap() {
    let mut w = Screen::new();
    let mut t = Texts { far_bytes: 0, ..Texts::default() };
    let mut s = scene(&[(10.0, 5.0, Ink::Text)], None);
    w.frame(|p| show(p, &mut s, &mut t, 0.0, 2.0));
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 3000.0, 2.0)), laid(0));
    assert!(s.chunks[0].geometry.vertices.is_empty());
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 0.0, 2.0)), laid(1));
}

#[test]
fn a_zoom_scales_the_texts_and_lays_them_out_when_it_rests() {
    let mut w = Screen::new();
    let mut t = Texts::default();
    // The second is too small to be drawn at first.
    let mut s = scene(&[(10.0, 5.0, Ink::Text), (50.0, 1.0, Ink::Text)], None);
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 0.0, 1.0)), laid(1));
    let first = kept(&s);
    // egui asks for some frames of its own at first.
    for _ in 0..3 {
        w.frame(|p| show(p, &mut s, &mut t, 0.0, 1.0));
    }
    assert!(w.next > Duration::from_secs(1), "at rest: {:?}", w.next);
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 0.0, 1.2)), laid(0));
    assert!(same(&first, &s));
    assert!(w.next <= Duration::from_secs_f64(REST), "a frame for when it rests, without any input: {:?}", w.next);
    // It comes into sight while the zoom goes on; the painter shows it at once too.
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 0.0, 4.0)), laid(1));
    w.time += 0.1;
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 0.0, 4.0)), laid(0), "not at rest yet");
    w.time += 0.1;
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 0.0, 4.0)), laid(1), "the first at its new size");
    assert!(!Arc::ptr_eq(&first[0], &s.chunks[0].geometry));
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 0.0, 4.0)), laid(0));
    assert!(w.next > Duration::from_secs(1), "nothing left to wait for: {:?}", w.next);
}

#[test]
fn a_rebuild_of_the_atlas_lays_the_texts_near_the_view_out_once() {
    let mut w = Screen::new();
    let mut t = Texts::default();
    let mut s = scene(&[(10.0, 5.0, Ink::Text), (3000.0, 5.0, Ink::Text)], None);
    w.frame(|p| {
        fill_atlas(p, 0.3);
        show(p, &mut s, &mut t, 3000.0, 2.0);
        show(p, &mut s, &mut t, 0.0, 2.0);
    });
    let first = kept(&s);
    w.frame(|p| {
        assert_eq!(show(p, &mut s, &mut t, 0.0, 2.0), laid(0));
        fill_atlas(p, 0.81);
    });
    w.frame(|p| {
        assert_eq!(show(p, &mut s, &mut t, 0.0, 2.0), LaidOut { texts: 1, atlas_rebuilt: true });
        // The places in the atlas are those of the text the painter draws now.
        let st = TextStyle::plain(5.0, Anchor::Left, VAnchor::Bottom);
        let shape = &text_shapes(p, Pos2::ZERO, 2.0, "Text 1", &st, Color32::BLACK)[0];
        let now: Vec<Pos2> = text_mesh(p, shape, [1, 1]).vertices.iter().map(|v| v.uv).collect();
        let uv: Vec<Pos2> = s.chunks[0].geometry.vertices.iter().map(|v| pos2(v.uv[0].into(), v.uv[1].into())).collect();
        assert_eq!(uv, now);
    });
    assert!(!Arc::ptr_eq(&first[0], &s.chunks[0].geometry));
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 0.0, 2.0)), laid(0));
    // The one away from the view is void too: laid out when it comes near.
    assert_eq!(w.frame(|p| show(p, &mut s, &mut t, 2950.0, 2.0)), laid(1));
}

#[test]
fn a_text_in_another_ink_is_laid_out_alone() {
    let mut w = Screen::new();
    let mut t = Texts::default();
    let mut a = scene(&[(10.0, 5.0, Ink::Text), (60.0, 5.0, Ink::Text)], None);
    w.frame(|p| show(p, &mut a, &mut t, 0.0, 2.0));
    let mut b = scene(&[(10.0, 5.0, Ink::Text), (60.0, 5.0, Ink::Selected)], Some(&a));
    assert_eq!(w.frame(|p| show(p, &mut b, &mut t, 0.0, 2.0)), laid(1));
    assert!(Arc::ptr_eq(&a.chunks[0].geometry, &b.chunks[0].geometry));
    assert!(b.chunks[1].geometry.vertices.iter().all(|v| v.ink == ink_code(Ink::Selected)));
}

#[test]
fn windows_of_different_scale_keep_their_texts() {
    let mut w = Screen::new();
    let second = ViewportId::from_hash_of(SECOND);
    let items = [(10.0, 5.0, Ink::Text)];
    let (mut a, mut b) = (scene(&items, None), scene(&items, None));
    let (mut ta, mut tb) = (Texts::default(), Texts::default());
    assert_eq!(w.frame(|p| show(p, &mut a, &mut ta, 0.0, 2.0)), laid(1));
    assert_eq!(w.frame_of(second, |p| {
        assert_eq!(p.pixels_per_point(), 1.5);
        show(p, &mut b, &mut tb, 0.0, 2.0)
    }), laid(1));
    for _ in 0..3 {
        assert_eq!(w.frame(|p| show(p, &mut a, &mut ta, 0.0, 2.0)), laid(0));
        assert_eq!(w.frame_of(second, |p| show(p, &mut b, &mut tb, 0.0, 2.0)), laid(0));
    }
    // A window moved to a screen of the other scale lays its texts out for it.
    assert_eq!(w.frame_of(second, |p| show(p, &mut a, &mut ta, 0.0, 2.0)).texts, 1);
}

/// The browser draws emoji in their own colours: they take the opacity of the ink, not its colour.
#[test]
fn a_glyph_with_colours_of_its_own_is_not_tinted() {
    use egui::epaint::text::{GlyphBitmap, GlyphRasterizer, RasterizedGlyph};
    let mut w = Screen::new();
    w.ctx.add_glyph_rasterizer(GlyphRasterizer::new("test", |_| {
        let image = egui::ColorImage::filled([8, 8], Color32::RED);
        Some(RasterizedGlyph { bitmap: GlyphBitmap { image, offset_px: vec2(0.0, -8.0), is_color: true }, advance_px: 8.0 })
    }));
    let mut b = SceneBuilder::default();
    // The second is in no font.
    for (i, text) in ["A", "\u{10FFFD}"].into_iter().enumerate() {
        b.item(Some(i as u64));
        b.text(p(10.0, 50.0), text, 5.0, Anchor::Left, VAnchor::Bottom, Ink::Selected);
    }
    let mut s = b.finish(None);
    let (mut t, pal) = (Texts::default(), Palette::with_sheet(false, crate::env::Sheet::White));
    let colours = w.frame(|p| {
        let view = View::of(p, Pos2::ZERO, 2.0, &pal);
        s.lay_out(&mut t, p, &view);
        [0, 1].map(|i| s.chunks[i].geometry.vertices.iter().map(|v| view.vertex(v).color).collect::<Vec<_>>())
    });
    assert_eq!(colours, [vec![pal.ink(Ink::Selected); 4], vec![Color32::WHITE; 4]]);
}
