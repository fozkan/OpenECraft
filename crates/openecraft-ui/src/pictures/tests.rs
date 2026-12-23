use super::*;

fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[test]
fn a_picture_larger_than_a_texture_is_shrunk_keeping_its_aspect_ratio() {
    // A logo wider than old graphics cards take (#365) …
    let image = decode(&png(5000, 1000), 4096).unwrap();
    assert_eq!(image.resolution(), [4096, 819]);
    // … and a very thin one keeps a row of pixels.
    let image = decode(&png(9000, 2), 4096).unwrap();
    assert_eq!(image.resolution(), [4096, 1]);
}

#[test]
fn a_picture_that_fits_keeps_its_size() {
    assert_eq!(decode(&png(640, 480), 4096).unwrap().resolution(), [640, 480]);
    assert_eq!(decode(&png(4096, 10), 4096).unwrap().resolution(), [4096, 10]);
}

#[test]
fn a_file_that_is_no_picture_is_none() {
    assert!(decode(b"not a picture", 4096).is_none());
    assert!(fitted(image::RgbaImage::new(0, 0), 4096).is_none());
}
