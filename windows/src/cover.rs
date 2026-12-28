//! Checks a cover, crops it to a square and encodes it again. Received bytes never go straight to a page.
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{codecs::jpeg::JpegEncoder, imageops, imageops::FilterType, DynamicImage, ImageReader, RgbImage, RgbaImage};
use std::io::Cursor;

pub struct Cover {
    pub url: String, // for the pages
    pub key: String, // changes when the picture does
    pub small: Vec<u8>, // PNG, for the background
}

pub fn read(bytes: &[u8], spotify: bool) -> Option<Cover> {
    if bytes.len() > 20_000_000 {
        return None;
    }
    let r = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let (w, h) = r.into_dimensions().ok()?;
    if w < 16 || h < 16 || w > 10_000 || h > 10_000 {
        return None;
    }
    let img = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.decode().ok()?;
    let img = square(img, spotify);
    let mut jpg = Vec::new();
    img.write_with_encoder(JpegEncoder::new_with_quality(&mut jpg, 88)).ok()?;
    let mut small = Vec::new();
    imageops::resize(&img, 96, 96, FilterType::Triangle).write_to(&mut Cursor::new(&mut small), image::ImageFormat::Png).ok()?;
    Some(Cover { url: data_url("jpeg", &jpg), key: format!("{:016x}", hash(&small)), small })
}
pub fn data_url(kind: &str, bytes: &[u8]) -> String {
    format!("data:image/{kind};base64,{}", STANDARD.encode(bytes))
}
/// FNV-1a: stays the same between runs, unlike the hasher in std.
pub fn hash(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf29ce484222325, |h, v| (h ^ *v as u64).wrapping_mul(0x100000001b3))
}

fn square(img: DynamicImage, spotify: bool) -> RgbImage {
    let rgba = img.to_rgba8();
    let art = if spotify { spotify_art(&rgba) } else { None };
    let flat = flatten(&rgba);
    let (w, h) = flat.dimensions();
    let (x, y, w, h) = art.unwrap_or_else(|| {
        // A black border on a square cover may be part of the art, so trim bars only on clearly wide or tall images.
        if w.max(h) as f64 / w.min(h) as f64 > 1.1 { trimmed(&flat) } else { (0, 0, w, h) }
    });
    let s = w.min(h);
    let c = imageops::crop_imm(&flat, x + (w - s) / 2, y + (h - s) / 2, s, s).to_image();
    if s > 640 { imageops::resize(&c, 640, 640, FilterType::Triangle) } else { c }
}
fn flatten(i: &RgbaImage) -> RgbImage {
    RgbImage::from_fn(i.width(), i.height(), |x, y| {
        let p = i.get_pixel(x, y).0;
        image::Rgb([0, 1, 2].map(|c| (p[c] as u16 * p[3] as u16 / 255) as u8))
    })
}
/// The Spotify app gives Windows a 300 x 300 picture with the cover at the top and its logo below.
/// Crop it only when the margins around the cover really are empty.
fn spotify_art(i: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    if i.dimensions() != (300, 300) {
        return None;
    }
    let first = i.get_pixel(0, 0).0;
    let same = |p: [u8; 4]| (p[3] < 8 && first[3] < 8) || (0..4).all(|c| p[c].abs_diff(first[c]) < 8);
    let empty = (0..300).all(|y| (0..30).chain(271..300).all(|x| same(i.get_pixel(x, y).0)));
    let art = (40..260).any(|x| !same(i.get_pixel(x, 120).0));
    (empty && art).then_some((34, 1, 233, 233))
}
/// The area without black bars of equal thickness on opposite sides. If only one side is dark, it is part of the picture.
fn trimmed(img: &RgbImage) -> (u32, u32, u32, u32) {
    const N: u32 = 200;
    let (w, h) = img.dimensions();
    let g = imageops::resize(img, N, N, FilterType::Triangle);
    let bar = |row: bool| -> f64 {
        let dark = |i: u32| (0..N).filter(|j| g.get_pixel(if row { *j } else { i }, if row { i } else { *j }).0.iter().any(|v| *v > 24)).count() as u32 <= N / 50;
        let a = (0..N / 2).find(|i| !dark(*i)).unwrap_or(0);
        let b = (0..N / 2).find(|i| !dark(N - 1 - i)).unwrap_or(0);
        if a.min(b) < 4 || a.abs_diff(b) > 4 || a.max(b) > N * 3 / 10 { 0. } else { (a.max(b) + 1) as f64 / N as f64 } // include the blurred line at the edge
    };
    let (dx, dy) = ((bar(false) * w as f64) as u32, (bar(true) * h as f64) as u32);
    (dx, dy, w - 2 * dx, h - 2 * dy)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn png(i: &RgbaImage) -> Vec<u8> {
        let mut v = Vec::new();
        i.write_to(&mut Cursor::new(&mut v), image::ImageFormat::Png).unwrap();
        v
    }
    fn size(c: &Cover) -> (u32, u32) {
        let b = STANDARD.decode(c.url.split(',').nth(1).unwrap()).unwrap();
        image::load_from_memory(&b).unwrap().to_rgb8().dimensions()
    }
    #[test]
    fn crops_the_spotify_logo_only_when_it_is_there() {
        let red = image::Rgba([200, 20, 20, 255]);
        let logo = RgbaImage::from_fn(300, 300, |x, y| if (34..267).contains(&x) && (1..234).contains(&y) { red } else { image::Rgba([0; 4]) });
        assert_eq!(size(&read(&png(&logo), true).unwrap()), (233, 233));
        assert_eq!(size(&read(&png(&logo), false).unwrap()), (300, 300));
        let full = RgbaImage::from_fn(300, 300, |x, y| image::Rgba([x as u8, y as u8, 90, 255]));
        assert_eq!(size(&read(&png(&full), true).unwrap()), (300, 300));
        assert_eq!(size(&read(&png(&RgbaImage::from_pixel(300, 300, red)), true).unwrap()), (300, 300));
    }
    #[test]
    fn makes_wide_pictures_square_without_bars() {
        let wide = RgbaImage::from_fn(480, 360, |_, y| if (45..315).contains(&y) { image::Rgba([90, 160, 220, 255]) } else { image::Rgba([0, 0, 0, 255]) });
        let (w, h) = size(&read(&png(&wide), false).unwrap());
        assert!(w == h && (255..=270).contains(&w), "{w} {h}");
    }
    #[test]
    fn refuses_what_is_not_a_picture() {
        assert!(read(b"not a picture", false).is_none());
        assert!(read(&png(&RgbaImage::new(4, 4)), false).is_none());
    }
}
