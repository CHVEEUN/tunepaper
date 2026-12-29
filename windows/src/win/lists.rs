//! The card with saved playlists. It opens above the player, only while it is needed.
use super::{calendar::agent, desktop, now, open, post, timer, App, Event, T_LISTS, T_PLAY};
use crate::{layout::{px, Rect}, playlists::{clean, Playlist, Service}, sources::Kind};
use serde_json::{json, Value};
use std::time::Duration;
use windows::{core::Result, Win32::{Foundation::POINT, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

/// The playlist that was just sent to Spotify, and what played before.
pub struct Starting {
    url: String,
    before: Option<(String, String, f64)>,
}

impl App {
    fn lists_width(&self) -> f64 {
        let p = self.places();
        (p.stage.w as f64 / p.scale).min(340.)
    }
    /// The height available above the player, in page pixels.
    fn lists_space(&self) -> f64 {
        let p = self.places();
        ((self.rect(self.controls).y - p.stage.y) as f64 / p.scale - 8.).clamp(60., 420.)
    }
    pub fn toggle_lists(&mut self) -> Result<()> {
        if self.lists.is_some() {
            self.close_lists();
            return Ok(());
        }
        let p = self.places();
        // Off the screen until its page reports its height.
        let r = Rect { x: -30_000, y: -30_000, w: px(self.lists_width(), p.scale), h: px(60., p.scale) };
        let h = desktop::panel(&self.layer, r, true, true)?;
        self.lists = Some(self.view(h, "lists", r, p.scale)?);
        self.restack();
        desktop::keep_order(h);
        unsafe {
            let _ = SetForegroundWindow(h);
            // Forget earlier clicks.
            for k in [VK_LBUTTON, VK_RBUTTON] { GetAsyncKeyState(k.0 as i32); }
        }
        timer(T_LISTS, 100);
        Ok(())
    }
    pub fn close_lists(&mut self) {
        if let Some(id) = self.lists.take() { self.close(id) }
    }
    pub fn place_lists(&mut self) {
        let Some(id) = self.lists.filter(|_| self.lists_height > 0.) else { return };
        let (s, c) = (self.places().scale, self.rect(self.controls));
        let (w, h) = (px(self.lists_width(), s), px(self.lists_height.clamp(60., self.lists_space()), s));
        self.place(id, Rect { x: c.x + (c.w - w) / 2, y: c.y - px(8., s) - h, w, h }, s);
    }
    /// Pressing anywhere else closes it. The player keeps it open, so that its button can close it.
    pub fn watch_lists(&mut self) {
        let Some(id) = self.lists else { return };
        let mut p = POINT::default();
        // The lowest bit is set if the button was pressed since the last call.
        let pressed = unsafe {
            GetCursorPos(&mut p).ok();
            [VK_LBUTTON, VK_RBUTTON].map(|k| GetAsyncKeyState(k.0 as i32) != 0).contains(&true)
        };
        let on = |r: Rect| p.x >= r.x && p.x < r.x + r.w && p.y >= r.y && p.y < r.y + r.h;
        if pressed && !on(self.rect(id)) && !on(self.rect(self.controls)) { self.close_lists() } else { timer(T_LISTS, 100) }
    }
    fn lists_json(&self) -> Vec<Value> {
        self.playlists.iter().map(Playlist::json).collect()
    }
    pub fn lists_page(&mut self, id: u32, m: &Value) {
        let which = self.playlists.iter().position(|p| m["id"] == p.id());
        match m["cmd"].as_str().unwrap_or("") {
            "ready" => {
                self.lists_height = 0.;
                self.views[&id].focus();
                self.views[&id].send(&json!({"type": "lists", "items": self.lists_json(), "max": self.lists_space()}));
            }
            "listsSize" => if let Some(h) = m["h"].as_f64().filter(|h| h.is_finite()) {
                self.lists_height = h.max(60.);
                self.place_lists();
            },
            "addList" => match Playlist::from_link(m["link"].as_str().unwrap_or("")) {
                None => self.list_added(id, None, Some("listBadLink")),
                Some(p) if self.playlists.iter().any(|q| q.id() == p.id()) => self.list_added(id, None, Some("listTwice")),
                // Asks for the name once, when the link is added. It is saved either way.
                Some(p) => { std::thread::spawn(move || {
                    let name = p.lookup().and_then(|u| title(&u)).unwrap_or_default();
                    post(Event::ListNamed(id, Playlist { name: clean(&name), ..p }));
                }); }
            },
            "renameList" => if let (Some(i), Some(n)) = (which, m["name"].as_str().map(clean).filter(|n| !n.is_empty())) {
                self.playlists[i].name = n;
                self.save_lists();
            },
            "removeList" => if let Some(i) = which {
                self.playlists.remove(i);
                self.save_lists();
            },
            "moveList" => if let (Some(i), Some(by @ (1 | -1))) = (which, m["by"].as_i64()) {
                let to = i as i64 + by;
                if (0..self.playlists.len() as i64).contains(&to) {
                    self.playlists.swap(i, to as usize);
                    self.save_lists();
                }
            },
            "playList" => if let Some(i) = which { self.play_list(id, self.playlists[i].clone()) },
            _ => {}
        }
    }
    fn save_lists(&self) {
        self.store.save_playlists(&self.lists_json().into());
    }
    pub fn list_named(&mut self, view: u32, mut p: Playlist) {
        if self.playlists.iter().any(|q| q.id() == p.id()) { return self.list_added(view, None, None) }
        if p.name.is_empty() { p.name = p.code.strip_prefix('@').map_or_else(|| self.t(p.plain_name()).into(), Into::into) }
        let id = p.id();
        self.playlists.push(p);
        self.save_lists();
        self.list_added(view, Some(id), None);
    }
    fn list_added(&self, view: u32, added: Option<String>, error: Option<&str>) {
        if let Some(v) = self.views.get(&view) {
            v.send(&json!({"type": "listAdded", "items": self.lists_json(), "id": added, "error": error.map(|e| self.t(e))}));
        }
    }
    fn play_list(&mut self, view: u32, p: Playlist) {
        if p.service != Service::Spotify {
            open(&p.url());
            return self.close_lists();
        }
        let note = |k| self.views[&view].send(&json!({"type": "listNote", "text": self.t(k)}));
        if !self.sources.installed { return note("spotifyMissing") }
        note("listStarting");
        let before = self.sources.track(Kind::Spotify).map(|t| (t.title.clone(), t.artist.clone(), t.position(now())));
        // Spotify has no official way to start a playlist from another program. This form of the address starts it in some versions and opens it in others.
        open(&format!("{}:play", p.url()));
        timer(T_PLAY, if before.is_some() { 4000 } else { 9000 });
        self.starting = Some(Starting { url: p.url(), before });
    }
    /// Another song, or the same one from the beginning, means that it worked.
    pub fn check_started(&mut self) {
        let Some(s) = &self.starting else { return };
        let started = self.sources.spotify.as_ref().filter(|t| t.playing).is_some_and(|t| match &s.before {
            Some((title, artist, at)) => t.title != *title || t.artist != *artist || t.position(now()) < at - 2000.,
            None => true,
        });
        if started {
            super::note("playlist started");
            self.starting = None;
            self.close_lists();
        }
    }
    /// If the song has not changed, shows the playlist in Spotify, so you can press play there.
    pub fn give_up_starting(&mut self) {
        if let Some(s) = self.starting.take() {
            super::note("playlist opened only");
            open(&s.url);
            self.close_lists();
        }
    }
}
fn title(url: &str) -> Option<String> {
    let mut r = agent(Duration::from_secs(6)).get(url).header("User-Agent", "Tunepaper").call().ok()?;
    let b = r.body_mut().with_config().limit(1_000_000).read_to_vec().ok()?;
    serde_json::from_slice::<Value>(&b).ok()?["title"].as_str().map(Into::into)
}
