//! Where everything goes on the main display. The cards keep clear of desktop icons on their side.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub id: isize, // lasts as long as the display is the same
    pub frame: Rect,
    pub work: Rect, // without the taskbar
    pub scale: f64,
    pub primary: bool,
}
/// In physical pixels. `scale` turns page pixels into these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    pub scale: f64,
    pub screen: Rect,
    pub cards: Rect,
    pub stage: Rect,
    pub calendar: Rect,
}
pub const GEAR: f64 = 36.;

pub fn px(v: f64, scale: f64) -> i32 {
    (v * scale).round() as i32
}
/// How far the cards have to be from their edge to miss the icons there. If there is no room for that, the icons do not count.
fn clear(d: &Display, left: bool, icons: &[Rect], width: f64, most: f64) -> f64 {
    let (w, s) = (d.work, d.scale);
    // Each icon as a distance from the edge: where it starts and where it ends.
    let mut spans: Vec<_> = icons.iter().filter(|i| i.x < w.x + w.w && i.x + i.w > w.x && i.y < w.y + w.h && i.y + i.h > w.y)
        .map(|i| if left { (i.x - w.x, i.x + i.w - w.x) } else { (w.x + w.w - i.x - i.w, w.x + w.w - i.x) })
        .map(|(a, b)| (a as f64 / s, b as f64 / s)).collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut margin = 32f64;
    for (a, b) in spans {
        if a < margin + width && b > margin { margin = (b + 12.).ceil() }
    }
    if margin > most { 32. } else { margin }
}
impl Places {
    pub fn new(d: &Display, left: bool, icons: &[Rect]) -> Places {
        let s = d.scale;
        let (vx, vy, vw, vh) = (d.work.x as f64 / s, d.work.y as f64 / s, d.work.w as f64 / s, d.work.h as f64 / s);
        let mid = (d.frame.x as f64 + d.frame.w as f64 / 2.) / s;
        let width = 300.;
        let margin = clear(d, left, icons, width, (vw / 2. - width - 224.).max(32.));
        let cx = if left { vx + margin } else { vx + vw - margin - width };
        let (mut mid, mut half) = (mid, ((if left { mid - cx - width } else { cx - mid }) - 24.).min(430.));
        // On a narrow or upright display there is little room around the middle, so centre the view in the space next to the cards.
        if half < 300. {
            half = ((if left { vx + vw - 32. - cx - width - 24. } else { cx - 24. - vx - 32. }) / 2.).clamp(200., 300.);
            mid = if left { mid.max(cx + width + 24. + half) } else { mid.min(cx - 24. - half) };
        }
        let half = half.floor();
        let r = |x: f64, y: f64, w: f64, h: f64| Rect { x: px(x, s), y: px(y, s), w: px(w, s), h: px(h.max(1.), s) };
        Places {
            scale: s,
            screen: d.frame,
            cards: r(cx, vy + 28., width, vh - 48.),
            stage: r(mid - half, vy + 28., half * 2., vh - 42.),
            calendar: r(mid - half, vy + 66., half * 2., vh - 152.),
        }
    }
    /// A rectangle that the centre view reported in page pixels, kept inside it.
    pub fn in_stage(&self, x: f64, y: f64, w: f64, h: f64) -> Option<Rect> {
        let (sw, sh) = (self.stage.w as f64 / self.scale, self.stage.h as f64 / self.scale);
        let (x0, y0, x1, y1) = (x.clamp(0., sw), y.clamp(0., sh), (x + w).clamp(0., sw), (y + h).clamp(0., sh));
        (x1 > x0 && y1 > y0).then(|| Rect { x: self.stage.x + px(x0, self.scale), y: self.stage.y + px(y0, self.scale), w: px(x1 - x0, self.scale), h: px(y1 - y0, self.scale) })
    }
    /// The settings button. x is its left side and y its middle, both in page pixels.
    pub fn gear(&self, x: f64, y: f64) -> Rect {
        let (sw, sh) = (self.stage.w as f64 / self.scale, self.stage.h as f64 / self.scale);
        let (x, y, g) = ((x - 4.).clamp(0., sw - GEAR), y.clamp(0., sh) - GEAR / 2., px(GEAR, self.scale));
        Rect { x: self.stage.x + px(x, self.scale), y: self.stage.y + px(y, self.scale), w: g, h: g }
    }
    pub fn card(&self, h: f64) -> Rect {
        Rect { h: px(h.max(60.), self.scale).min(self.cards.h), ..self.cards }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_overlaps_or_leaves_the_screen() {
        for (w, h, scale) in [(1920, 1080, 1.), (1366, 768, 1.), (2560, 1440, 1.25), (3840, 2160, 1.5), (2880, 1800, 2.), (3440, 1440, 1.), (1080, 1920, 1.), (1440, 2560, 1.5)] {
            for left in [true, false] {
                let frame = Rect { x: -w, y: 40, w, h };
                let d = Display { id: 1, frame, work: Rect { h: h - (48. * scale) as i32, ..frame }, scale, primary: true };
                let p = Places::new(&d, left, &[]);
                for r in [p.cards, p.stage, p.calendar] {
                    assert!(r.x >= frame.x && r.x + r.w <= frame.x + w && r.y >= frame.y && r.y + r.h <= d.work.y + d.work.h, "{w}x{h} {scale} {r:?}");
                }
                assert!(if left { p.cards.x + p.cards.w <= p.stage.x } else { p.stage.x + p.stage.w <= p.cards.x }, "{w}x{h} {scale} {left}");
                assert!(p.in_stage(-5., 10., 1e6, 30.).unwrap().w <= p.stage.w);
                assert!(p.in_stage(1e6, 0., 10., 10.).is_none());
            }
        }
    }
    #[test]
    fn cards_miss_the_icons_on_their_side() {
        let frame = Rect { x: 0, y: 0, w: 1920, h: 1080 };
        let d = Display { id: 1, frame, work: Rect { h: 1032, ..frame }, scale: 1., primary: true };
        let at = |x: i32| Rect { x, y: 100, w: 76, h: 100 };
        let (one, two) = ([at(0), at(76), at(1824)], [at(1824), at(1748)]);
        assert_eq!(Places::new(&d, false, &one).cards.x, 1824 - 12 - 300);
        assert_eq!(Places::new(&d, true, &one).cards.x, 152 + 12);
        assert_eq!(Places::new(&d, false, &two).cards.x, 1748 - 12 - 300);
        // An icon on another display, or a desktop full of icons, changes nothing.
        let full: Vec<_> = (0..25).map(|i| at(i * 76)).collect();
        for icons in [&[at(1924)][..], &full] {
            assert_eq!(Places::new(&d, false, icons), Places::new(&d, false, &[]));
        }
        for left in [true, false] {
            let p = Places::new(&d, left, &two);
            assert!(if left { p.cards.x + p.cards.w <= p.stage.x } else { p.stage.x + p.stage.w <= p.cards.x });
        }
    }
}
