//! Works out how bright a blurred album cover is, then darkens (or lightens) only as much as the text needs.
//! A port of ../../Look.swift. Both use the layout and filters of background.html, so change all three together.
use image::{imageops::FilterType, RgbImage};
use std::ops::RangeInclusive;

pub type Rgb = [f64; 3];
pub const N: usize = 32;
const DARK_GLASS: Rgb = [14. / 255., 19. / 255., 27. / 255.];
const LIGHT_GLASS: Rgb = [250. / 255., 248. / 255., 244. / 255.];
const LIGHT_INK: Rgb = [1.; 3];
const DARK_INK: Rgb = [20. / 255., 22. / 255., 26. / 255.];
const ACCENT: Rgb = [1., 179. / 255., 138. / 255.]; // same as --now in the pages
const DARK_ACCENT: Rgb = [143. / 255., 58. / 255., 12. / 255.];
const FINE: f64 = 0.3; // keep white text while it needs no stronger overlay than this
const DIM: f64 = 0.78; // opacity of dimmed text; same value in stage.html and controls.html
const CARD_DIM: f64 = 0.88; // dimmed text on cards; same value as --dim in panel.html

#[derive(Clone, Debug)]
pub struct Look {
    /// White text on everything, or dark text on everything.
    pub light: bool,
    /// Strength of the even overlay on every display: black under white text, white under dark text.
    pub veil: f64,
    pub ink: Rgb,
    pub glass: f64,
    pub fill: Rgb,
}
impl Default for Look {
    fn default() -> Self {
        Look { light: true, veil: 0.4, ink: LIGHT_INK, glass: 0.42, fill: DARK_GLASS }
    }
}

/// Horizontal areas, from the left edge of the screen.
#[derive(Clone, Debug)]
pub struct Zones {
    pub cards: RangeInclusive<f64>,
    pub stage: RangeInclusive<f64>,
    /// Where most desktop icons are.
    pub icons: RangeInclusive<f64>,
}
impl Zones {
    /// The width used by small text (song title, time, progress bar).
    fn text(&self) -> RangeInclusive<f64> {
        let mid = (self.stage.start() + self.stage.end()) / 2.;
        self.stage.start().max(mid - 260.)..=self.stage.end().min(mid + 260.)
    }
}

fn lum(c: Rgb) -> f64 {
    let l = |v: f64| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2])
}
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
pub fn mix(under: Rgb, over: Rgb, a: f64) -> Rgb {
    std::array::from_fn(|i| under[i] * (1. - a) + over[i] * a)
}

/// The cover shrunk to N x N.
pub fn grid(img: &RgbImage) -> Vec<Rgb> {
    image::imageops::resize(img, N as u32, N as u32, FilterType::Triangle).pixels().map(|p| p.0.map(|v| v as f64 / 255.)).collect()
}

/// The blurred cover colour at a point on screen (from the top left), before darkening.
fn color(g: &[Rgb], x: f64, y: f64, (w, h): (f64, f64), calm: bool, bright: bool) -> Rgb {
    let (n, s) = (N as f64, w.max(h) * 1.24);
    let (u, v) = ((x + (s - w) / 2.) / s * n - 0.5, (y + (s - h) / 2.) / s * n - 0.5);
    let sigma = 70. / s * n;
    let (mut sum, mut total) = ([0.; 3], 0.);
    for j in 0..N {
        for i in 0..N {
            let d = ((i as f64 - u).powi(2) + (j as f64 - v).powi(2)) / (2. * sigma * sigma);
            if d > 8. {
                continue;
            }
            let k = (-d).exp();
            for c in 0..3 {
                sum[c] += g[j * N + i][c] * k;
            }
            total += k;
        }
    }
    let c = sum.map(|v| v / total);
    let gray = 0.213 * c[0] + 0.715 * c[1] + 0.072 * c[2];
    let (sat, dark) = (if calm { 0.65 } else { 1.1 }, if calm && !bright { 0.72 } else { 1. });
    c.map(|v| ((gray + (v - gray) * sat) * dark).clamp(0., 1.))
}

fn steps(from: f64, to: f64, by: f64) -> impl Iterator<Item = f64> {
    (0..).map(move |i| from + by * i as f64).take_while(move |v| *v <= to + 1e-9)
}
fn least(from: f64, to: f64, ok: impl Fn(f64) -> bool) -> f64 {
    steps(from, to, 0.02).find(|a| ok(*a)).unwrap_or(to)
}

pub fn solve(g: &[Rgb], size: (f64, f64), z: &Zones, calm: bool) -> Look {
    let points = |r: &RangeInclusive<f64>, calm: bool, bright: bool| -> Vec<Rgb> {
        steps(0., 1., 0.0625)
            .flat_map(|i| steps(0.03, 0.97, 0.047).map(move |j| (r.start() + (r.end() - r.start()) * i, size.1 * j)))
            .map(|(x, y)| color(g, x, y, size, calm, bright))
            .collect()
    };
    // The weakest even overlay that makes the text readable: 4.5:1 for small dimmed text (a little more to allow for error),
    // 3:1 for the large weekday and date.
    let veil = |light: bool, calm: bool| {
        let (small, wide) = (points(&z.text(), calm, !light), points(&z.stage, calm, !light));
        let (over, ink, enough) = if light { ([0.; 3], LIGHT_INK, 4.8) } else { ([1.; 3], shade_of_ink(&small), 5.2) };
        // Windows always draws icon names in white with a shadow, so white text also looks after them a little.
        let icons = if light { points(&z.icons, calm, false) } else { vec![] };
        let a = least(0., 0.8, |a| {
            small.iter().all(|p| {
                let b = mix(*p, over, a);
                contrast(mix(b, ink, DIM), b) >= enough
            }) && wide.iter().all(|p| contrast(ink, mix(*p, over, a)) >= 3.)
                && icons.iter().all(|p| contrast(ink, mix(*p, over, a)) >= 2.)
        });
        (a, ink)
    };
    // Chosen from the cover at full brightness, so the same album keeps its version when the music stops.
    let white = veil(true, false).0;
    let light = white <= FINE || veil(false, false).0 >= white - 0.04;
    let (veil, ink) = veil(light, calm);
    // Cards leave the background alone and rely on their own fill for readable text.
    let under: Vec<Rgb> = points(&z.cards, calm, !light).iter().map(|p| mix(*p, [if light { 0. } else { 1. }; 3], veil)).collect();
    let fill = tint(&under, light);
    let glass = least(if light { 0.12 } else { 0.10 }, 0.9, |a| {
        under.iter().all(|u| {
            let b = mix(*u, fill, a);
            contrast(mix(b, ink, CARD_DIM), b) >= 4.8 && contrast(if light { ACCENT } else { DARK_ACCENT }, b) >= 3.3
        })
    });
    Look { light, veil, ink, glass, fill }
}
fn average(cs: &[Rgb]) -> Rgb {
    std::array::from_fn(|i| cs.iter().map(|c| c[i]).sum::<f64>() / cs.len().max(1) as f64)
}
/// Dark text with a hint of the album's colour.
fn shade_of_ink(cs: &[Rgb]) -> Rgb {
    let c = average(cs);
    let gray = (c[0] + c[1] + c[2]) / 3.;
    std::array::from_fn(|i| (DARK_INK[i] + (c[i] - gray) * 0.25).clamp(0.03, 0.17))
}

/// A fill tinted with the average colour behind the cards. Stays near the base colour on dark backgrounds, where hue is unreliable.
fn tint(cs: &[Rgb], dark: bool) -> Rgb {
    let c = average(cs);
    let top = c[0].max(c[1]).max(c[2]);
    let base = if dark { DARK_GLASS } else { LIGHT_GLASS };
    if top <= 0.02 {
        return base;
    }
    let (level, strength) = if dark { (0.13, 0.8) } else { (1., 0.45) };
    mix(base, c.map(|v| v / top * level), strength * (top / 0.4).min(1.))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SIZE: (f64, f64) = (1920., 1080.);
    fn zones() -> Zones {
        Zones { cards: 1588.0..=1888.0, stage: 530.0..=1390.0, icons: 0.0..=230. }
    }
    fn plain(c: [u8; 3]) -> RgbImage {
        RgbImage::from_pixel(96, 96, image::Rgb(c))
    }
    #[test]
    fn text_is_readable_on_any_cover() {
        for c in [[255, 255, 255], [0, 0, 0], [250, 220, 40], [30, 60, 200], [128, 128, 128], [255, 0, 90], [190, 190, 190], [120, 220, 150]] {
            let g = grid(&plain(c));
            for calm in [true, false] {
                let l = solve(&g, SIZE, &zones(), calm);
                let at = |x: f64| mix(color(&g, x, 500., SIZE, calm, !l.light), [if l.light { 0. } else { 1. }; 3], l.veil);
                let (mid, card) = (at(960.), mix(at(1700.), l.fill, l.glass));
                assert!(contrast(mix(mid, l.ink, DIM), mid) >= 4.5, "{c:?} {calm} centre {l:?}");
                assert!(contrast(mix(card, l.ink, CARD_DIM), card) >= 4.5, "{c:?} {calm} card {l:?}");
            }
        }
    }
    #[test]
    fn white_covers_get_dark_text_and_keep_it_when_the_music_stops() {
        for (c, light) in [([255, 255, 255], false), ([240, 235, 225], false), ([20, 20, 30], true), ([90, 60, 50], true)] {
            for calm in [true, false] {
                assert_eq!(solve(&grid(&plain(c)), SIZE, &zones(), calm).light, light, "{c:?} {calm}");
            }
        }
    }
}
