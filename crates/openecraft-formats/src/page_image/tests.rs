use super::*;
use openecraft_core::sample::demo_project;
use openecraft_core::zip;
use std::collections::HashSet;

/// Width, height and RGB pixels of a PNG file.
fn decoded(bytes: &[u8]) -> (u32, u32, Vec<[u8; 3]>) {
    let mut reader = ::png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!((info.color_type, info.bit_depth), (::png::ColorType::Rgb, ::png::BitDepth::Eight));
    (info.width, info.height, data[..info.buffer_size()].as_chunks::<3>().0.to_vec())
}

fn png(prj: &Project, an: &Analysis, page: usize, width: i64, mode: OutputMode) -> Result<Vec<u8>, String> {
    picture(prj, an, page, Style::new(Format::Png, width, mode, None, None)?)
}

fn typed(prj: &Project, an: &Analysis, page: usize, format: Format, width: i64, bits: Option<i64>) -> Result<Vec<u8>, String> {
    picture(prj, an, page, Style::new(format, width, OutputMode::Colour, bits, None)?)
}

/// A picture of any type read by the `image` crate, which must take the bytes for that type.
fn read(bytes: &[u8], format: Format) -> ::image::DynamicImage {
    let expected = ::image::ImageFormat::from_extension(format.key()).unwrap();
    assert_eq!(::image::guess_format(bytes).unwrap(), expected);
    ::image::load_from_memory_with_format(bytes, expected).unwrap()
}

/// A page of a 50 x 5000 mm sheet.
fn strip() -> (Project, Analysis) {
    let mut prj = demo_project();
    let strip = openecraft_core::frame::PlotFrame { name: "Strip".into(), paper: openecraft_core::frame::Paper::Custom, custom: [50.0, 5000.0], ..Default::default() };
    openecraft_core::frame::set(&mut prj, strip).unwrap();
    prj.pages[0].frame = "Strip".into();
    let an = openecraft_analysis::builtin_analysis(&prj);
    (prj, an)
}

/// A page with nothing but its frame and what `draw` puts on it.
fn page_with(draw: impl FnOnce(&mut openecraft_core::model::Page)) -> (Project, Analysis) {
    let mut prj = Project::default();
    openecraft_core::ops::add_page(&mut prj, openecraft_core::model::PageKind::Schematic, 0);
    prj.pages.truncate(1);
    draw(&mut prj.pages[0]);
    let an = openecraft_analysis::builtin_analysis(&prj);
    (prj, an)
}

fn setup() -> (Project, Analysis) {
    let prj = demo_project();
    let an = openecraft_analysis::builtin_analysis(&prj);
    (prj, an)
}

#[test]
fn a_thumbnail_is_made_again_only_when_the_page_draws_something_else() {
    let (mut prj, an) = setup();
    let first = thumbnail(&prj, &an, 1, 300, None).unwrap().unwrap();
    assert_eq!((first.size[0], first.rgba.len()), (300, 300 * first.size[1] * 4));
    assert!(first.size[1] < 300, "an A3 sheet on its side");
    assert!(first.rgba.chunks_exact(4).any(|p| p[0] < 128) && first.rgba.chunks_exact(4).all(|p| p[3] == 255));
    assert!(thumbnail(&prj, &an, 1, 300, Some(first.drawing)).unwrap().is_none());
    prj.pages[1].texts.push(openecraft_core::model::TextItem { id: 890_001, text: "New".into(), pos: openecraft_core::geom::p(100.0, 100.0), ..Default::default() });
    assert_ne!(thumbnail(&prj, &an, 1, 300, Some(first.drawing)).unwrap().unwrap().drawing, first.drawing);
}

fn coloured(pixels: &[[u8; 3]]) -> usize {
    pixels.iter().filter(|p| p[0].abs_diff(p[1]) > 2 || p[1].abs_diff(p[2]) > 2).count()
}

#[test]
fn a_page_is_drawn_at_the_width_in_the_proportions_of_its_sheet() {
    let (prj, an) = setup();
    let (w, h) = openecraft_core::frame::of_page(&prj, 0).size();
    for width in [300, 1200] {
        let (pw, ph, pixels) = decoded(&png(&prj, &an, 0, width, OutputMode::Colour).unwrap());
        assert_eq!(i64::from(pw), width);
        assert!((ph as f32 - width as f32 * h / w).abs() <= 1.5, "{pw} x {ph} for {w} x {h} mm");
        // Drawn on white, not transparent and not empty.
        assert_eq!(pixels[0], [255, 255, 255]);
        assert!(pixels.iter().any(|p| p[0] < 100));
    }
}

#[test]
fn black_and_white_has_no_colour() {
    let (prj, an) = setup();
    let page = (0..prj.pages.len()).find(|&i| coloured(&decoded(&png(&prj, &an, i, 800, OutputMode::Colour).unwrap()).2) > 0).expect("a page with colours");
    let (_, _, pixels) = decoded(&png(&prj, &an, page, 800, OutputMode::BlackWhite).unwrap());
    assert_eq!(coloured(&pixels), 0);
    assert!(pixels.iter().any(|p| p[0] < 100));
}

#[test]
fn texts_of_every_script_are_drawn() {
    let dark = |text: &str| {
        let mut prj = Project::default();
        openecraft_core::ops::add_page(&mut prj, openecraft_core::model::PageKind::Schematic, 0);
        prj.pages.truncate(1);
        prj.pages[0].texts.push(openecraft_core::model::TextItem { id: 9_999, pos: openecraft_core::geom::p(100.0, 100.0), text: text.into(), size: 20.0, ..Default::default() });
        let an = openecraft_analysis::builtin_analysis(&prj);
        decoded(&png(&prj, &an, 0, 1000, OutputMode::BlackWhite).unwrap()).2
    };
    let empty = dark("");
    let mut seen = HashSet::new();
    for text in ["K", "K\u{b}\u{1}K", "Ж", "页", "図", "면"] {
        let changed: Vec<usize> = dark(text).iter().zip(&empty).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
        assert!(changed.len() > 50, "{text}: {} pixels", changed.len());
        // Not the same box for every missing character.
        assert!(seen.insert(changed), "{text}");
    }
}

#[test]
fn the_width_has_limits() {
    let (prj, an) = setup();
    for width in [-1, 0, 99, 10_001] {
        assert_eq!(png(&prj, &an, 0, width, OutputMode::Colour).unwrap_err(), format!("A picture is 100 to 10000 pixels wide, not {width}"));
    }
}

#[test]
fn a_tall_page_is_refused_before_it_is_drawn() {
    let (prj, an) = strip();
    // 10000 x 1000000 pixels would be 40 GB.
    let err = png(&prj, &an, 0, 10_000, OutputMode::Colour).unwrap_err();
    assert!(err.starts_with("A picture of 10000 x ") && err.contains("150 million"), "{err}");
    let (pw, ph, _) = decoded(&png(&prj, &an, 0, 100, OutputMode::Colour).unwrap());
    assert_eq!(pw, 100);
    assert!(ph.abs_diff(10_000) <= 2, "{ph}");
}

#[test]
fn the_archive_has_a_file_per_page_named_after_it() {
    let (mut prj, _) = setup();
    prj.pages.truncate(3);
    prj.pages[0].name = "1".into();
    prj.pages[1].name = "a".into();
    prj.pages[2].name = "A".into();
    for page in &mut prj.pages {
        (page.function, page.location) = ("A1".into(), "CAB1".into());
    }
    let an = openecraft_analysis::builtin_analysis(&prj);
    let files = zip::read_zip(&pictures_zip(&prj, &an, &[0, 1, 2], Style::new(Format::Png, 400, OutputMode::Colour, None, None).unwrap(), Default::default()).unwrap()).unwrap();
    assert_eq!(files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["=A1+CAB1_1.png", "=A1+CAB1_a.png", "=A1+CAB1_A (2).png"]);
    for (i, (_, bytes)) in files.iter().enumerate() {
        assert_eq!(*bytes, png(&prj, &an, i, 400, OutputMode::Colour).unwrap());
    }
}

#[test]
fn every_type_shows_the_picture_of_the_png() {
    let (prj, an) = setup();
    // 803: rows whose bytes are no multiple of four and no whole number of eight pixels.
    let expected = read(&typed(&prj, &an, 0, Format::Png, 803, None).unwrap(), Format::Png).to_rgb8();
    for format in Format::ALL {
        let shown = read(&typed(&prj, &an, 0, format, 803, None).unwrap(), format).to_rgb8();
        assert_eq!(shown.dimensions(), expected.dimensions(), "{format:?}");
        let off = shown.as_raw().iter().zip(expected.as_raw()).map(|(a, b)| u64::from(a.abs_diff(*b))).sum::<u64>() as f64 / expected.as_raw().len() as f64;
        match format {
            Format::Jpg => assert!(off < 2.0, "{off}"),
            // 256 of the colours at most.
            Format::Gif => assert!(off < 0.1, "{off}"),
            _ => assert_eq!(off, 0.0, "{format:?}"),
        }
    }
}

#[test]
fn the_colours_a_gif_has_room_for_are_exact() {
    let pixels = |colours: u32| (0..colours).flat_map(|i| [i as u8, (i >> 8) as u8, 200, 255]).collect::<Vec<u8>>();
    let few = pixels(256);
    let (table, places) = palette(&few);
    assert_eq!(table.len(), 256);
    assert!(few.as_chunks::<4>().0.iter().all(|&[r, g, b, _]| table[places[index([r, g, b])] as usize] == [r, g, b]));
    // More of them: white, the most frequent, stays white and no colour moves far.
    let mut many = pixels(5000);
    many.extend([255; 40]);
    let (table, places) = palette(&many);
    assert!(table.len() <= 256 && table[places[index([255; 3])] as usize] == [255; 3]);
    let furthest = many.as_chunks::<4>().0.iter().map(|&[r, g, b, _]| { let p = table[places[index([r, g, b])] as usize]; p[0].abs_diff(r).max(p[1].abs_diff(g)).max(p[2].abs_diff(b)) }).max().unwrap();
    assert!(furthest <= 16, "{furthest}");
}

#[test]
fn grey_and_one_bit_pictures_have_no_other_levels() {
    let (prj, an) = setup();
    let greys = read(&typed(&prj, &an, 0, Format::Png, 803, None).unwrap(), Format::Png).to_rgb8().pixels().map(|p| grey(p.0)).collect::<Vec<u8>>();
    let bits = read(&typed(&prj, &an, 0, Format::Png, 803, Some(1)).unwrap(), Format::Png).to_luma8().into_raw();
    assert!(bits.contains(&0) && bits.contains(&255));
    for format in [Format::Png, Format::Bmp, Format::Gif, Format::Tiff] {
        let file = typed(&prj, &an, 0, format, 803, Some(8)).unwrap();
        assert!(read(&file, format).to_rgb8().pixels().map(|p| p.0).eq(greys.iter().map(|&g| [g; 3])), "{format:?}");
        let file = typed(&prj, &an, 0, format, 803, Some(1)).unwrap();
        assert!(read(&file, format).to_rgb8().pixels().map(|p| p.0).eq(bits.iter().map(|&g| [g; 3])), "{format:?}");
    }
    assert_eq!(read(&typed(&prj, &an, 0, Format::Jpg, 803, Some(8)).unwrap(), Format::Jpg).color(), ::image::ColorType::L8);
}

#[test]
fn a_thin_grey_line_stays_in_one_bit() {
    use openecraft_core::geom::p;
    use openecraft_core::model::Shape;
    let black = |line: bool| {
        let (prj, an) = page_with(|page| {
            if line {
                page.graphics_mut().shapes_mut().push(Shape { id: 9_999, a: p(100.0, 150.3), b: p(300.0, 150.3), width: 0.1, color: Some([0xc0; 3]), ..Default::default() });
            }
        });
        // A pixel is 4 mm wide.
        let image = read(&typed(&prj, &an, 0, Format::Tiff, 105, Some(1)).unwrap(), Format::Tiff).to_luma8();
        (30..70).filter(|&x| (35..40).any(|y| image.get_pixel(x, y).0 == [0])).count()
    };
    assert_eq!((black(false), black(true)), (0, 40));
}

#[test]
fn what_a_type_lacks_is_refused() {
    let style = |format, bits, quality| Style::new(format, 400, OutputMode::Colour, bits, quality).map(|_| ()).map_err(|e| e.to_string());
    assert_eq!(style(Format::Gif, Some(24), None).unwrap_err(), "A GIF picture has no colour depth of 24 bit");
    assert_eq!(style(Format::Jpg, Some(1), None).unwrap_err(), "A JPG picture has no colour depth of 1 bit");
    assert_eq!(style(Format::Tiff, Some(16), None).unwrap_err(), "A TIFF picture has no colour depth of 16 bit");
    assert_eq!(style(Format::Png, None, Some(50)).unwrap_err(), "A PNG picture has no quality: only JPG has one");
    assert_eq!(style(Format::Jpg, None, Some(101)).unwrap_err(), "The quality of a JPG picture is 1 to 100, not 101");
    assert_eq!(style(Format::Jpg, Some(8), Some(100)), Ok(()));
}

#[test]
fn a_tall_page_fits_the_types_with_large_sides() {
    let (prj, an) = strip();
    // 700 x 70000 pixels: below the limit of all types, above the sides of two.
    for format in [Format::Jpg, Format::Gif] {
        let err = typed(&prj, &an, 0, format, 700, None).unwrap_err();
        assert!(err.contains("at most 65535 pixels a side, not 70000"), "{err}");
    }
    assert_eq!(read(&typed(&prj, &an, 0, Format::Tiff, 700, Some(1)).unwrap(), Format::Tiff).height(), 70_000);
    // The `image` crate reads no bitmap as tall as this: the height in the head of the file.
    let bmp = typed(&prj, &an, 0, Format::Bmp, 700, Some(1)).unwrap();
    assert_eq!(bmp[22..26], 70_000u32.to_le_bytes());
}
