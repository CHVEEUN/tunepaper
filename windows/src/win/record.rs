//! Turns dragging the record up or down into volume changes. A window too faint to see lies over the part of the record that shows
//! and takes the mouse there. The centre view draws the record.
use super::{desktop, media, post, App, Event};
use crate::{layout::{px, Rect}, sources::Kind, volume::Target};
use serde_json::json;
use std::cell::Cell;
use windows::Win32::{Foundation::*, Graphics::Gdi::*, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}};

pub enum Mouse {
    Over(bool),
    Down,
    /// Up is positive, in physical pixels.
    Drag(i32),
    Up,
}
const WM_MOUSELEAVE: u32 = 0x2A3;
thread_local! {
    static OVER: Cell<bool> = const { Cell::new(false) };
    static DRAG: Cell<Option<i32>> = const { Cell::new(None) };
}
fn over(on: bool) {
    if OVER.replace(on) != on { post(Event::Mouse(Mouse::Over(on))) }
}
pub unsafe extern "system" fn record_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let y = || {
        let mut p = POINT::default();
        GetCursorPos(&mut p).ok();
        p.y
    };
    match m {
        WM_MOUSEMOVE => {
            if let Some(old) = DRAG.get() {
                let now = y();
                if now != old {
                    DRAG.set(Some(now));
                    post(Event::Mouse(Mouse::Drag(old - now)));
                }
            } else {
                over(true);
                TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }).ok();
            }
        }
        WM_MOUSELEAVE => if DRAG.get().is_none() { over(false) },
        WM_LBUTTONDOWN => {
            DRAG.set(Some(y()));
            SetCapture(h);
            over(true);
            post(Event::Mouse(Mouse::Down));
        }
        WM_LBUTTONUP => { ReleaseCapture().ok(); }
        // Also when the window goes away or another one takes the mouse in the middle of a drag.
        WM_CAPTURECHANGED => if DRAG.take().is_some() {
            post(Event::Mouse(Mouse::Up));
            let mut p = POINT::default();
            GetCursorPos(&mut p).ok();
            if WindowFromPoint(p) != h { over(false) }
        },
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        _ => return desktop::desk_proc(h, m, w, l),
    }
    LRESULT(0)
}

impl App {
    /// Puts the window over the record: `record_at` holds its centre, its radius and the edge of the cover, in page pixels of the centre view.
    pub fn place_record(&mut self) {
        let (p, [cx, cy, r, left]) = (self.places(), self.record_at);
        let s = p.scale;
        let Some(at) = (r > 0.).then(|| p.in_stage(left, cy - r, cx + r - left, r * 2.)).flatten() else {
            unsafe { if GetCapture() == self.record { ReleaseCapture().ok(); } }
            over(false);
            return desktop::show(self.record, false);
        };
        let (x, y, r) = (p.stage.x + px(cx, s) - at.x, p.stage.y + px(cy, s) - at.y, px(r, s));
        desktop::place(self.record, Rect { ..at });
        unsafe {
            // Windows takes over the region, so it is not deleted here.
            SetWindowRgn(self.record, Some(CreateEllipticRgn(x - r, y - r, x + r + 1, y + r + 1)), true);
        }
        desktop::show(self.record, true);
    }
    pub fn mouse(&mut self, m: Mouse) {
        match m {
            Mouse::Over(on) => return self.views[&self.stage].send(&json!({"type": "record", "over": on})),
            Mouse::Down => self.volume.begin(if self.shown == Kind::Spotify { Target::Spotify } else { Target::Pc }),
            Mouse::Drag(d) => self.volume.drag(d as f64 / self.places().scale),
            Mouse::Up => self.volume.end(),
        }
        self.volume_changed();
    }
    pub fn volume_changed(&mut self) {
        for d in self.volume.todo.drain(..) { self.sound.send(d).ok(); }
        if let Some(m) = self.volume.message(|k| self.t(k)) { self.views[&self.stage].send(&m) }
    }
    /// The commands of the player's buttons.
    pub fn press(&mut self, c: media::Cmd) {
        self.close_lists();
        self.media.send(c).ok();
    }
}
