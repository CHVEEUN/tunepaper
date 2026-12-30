//! The Windows app: one thread owns every window. Other threads and the web views only add events to a queue.
mod calendar;
mod desktop;
mod icons;
mod lists;
mod lyrics;
mod media;
mod record;
mod sound;
mod spotify;
mod store;
mod web;

use crate::{layout::{Places, Rect}, look, lyrics::{Lines, Song}, playlists::Playlist, prs, sources::{Kind, Sources, Track}, strings, volume::{Do, Volume}};
use desktop::{Layer, Monitor};
use chrono::Timelike;
use serde_json::{json, Value};
use std::{cell::RefCell, collections::{HashMap, VecDeque}, sync::{atomic::{AtomicBool, AtomicIsize, Ordering}, mpsc::Sender, Mutex}, time::{Instant, SystemTime, UNIX_EPOCH}};
use store::{Feed, Store};
use web::View;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Controller, ICoreWebView2Environment};
use windows::{core::{w, Result, HSTRING, PCWSTR}, Win32::{Foundation::*, Globalization::*, System::{Com::*, Registry::*, Threading::*}, UI::{Shell::*, WindowsAndMessaging::*}}};

pub const MAIN: PCWSTR = w!("TunepaperMain");
const WM_EVENTS: u32 = WM_APP + 1;
const WM_TRAY: u32 = WM_APP + 2;
const T_TICK: usize = 1;
const T_DISPLAYS: usize = 2;
const T_PRS: usize = 3;
const T_WAKE: usize = 4;
const T_REVEAL: usize = 5;
const T_SHOW: usize = 6;
const T_LISTS: usize = 7;

pub enum Event {
    Page(u32, Value),
    Reload(u32),
    Restart,
    Music { spotify: Option<Track>, other: Option<Track>, installed: bool },
    Calendar(Value),
    /// Address, name and colour, or the text that says what went wrong.
    FeedChecked(std::result::Result<(String, String, String), &'static str>),
    Stale(Vec<String>),
    Prs(Value),
    /// Where the desktop icons are.
    Icons(Vec<Rect>),
    Mouse(record::Mouse),
    VolumeRead(u32, Option<i32>),
    VolumeSet,
    /// The list's view, and the playlist with the name that was found.
    ListNamed(u32, Playlist),
    Lyrics(Song, Lines),
    /// Spotify has started the playlist, or shows it and can do no more.
    ListStarted(u32),
    Timer(usize),
    Displays,
    Woke,
    Explorer,
    Menu,
    Resized,
    FeedsClosed,
}
static EVENTS: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static PRS_BUSY: AtomicBool = AtomicBool::new(false);
thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static READY: RefCell<Vec<(u32, ICoreWebView2Controller)>> = const { RefCell::new(Vec::new()) };
}

pub fn post(e: Event) {
    EVENTS.lock().unwrap().push_back(e);
    wake();
}
fn wake() {
    let h = HWND(WINDOW.load(Ordering::Relaxed) as _);
    if !h.is_invalid() {
        unsafe { PostMessageW(Some(h), WM_EVENTS, WPARAM(0), LPARAM(0)).ok() };
    }
}
pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0., |d| d.as_secs_f64() * 1000.)
}

/// Adds a line to tunepaper.log next to the program, only if that file exists. Never log titles, events or addresses.
pub fn note(text: &str) {
    use std::io::Write;
    let Some(p) = std::env::current_exe().ok().map(|e| e.with_file_name("tunepaper.log")) else { return };
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(p) {
        let _ = writeln!(f, "{} {text}", chrono::Local::now().format("%H:%M:%S%.3f"));
    }
}

struct App {
    env: ICoreWebView2Environment,
    store: Store,
    ko: bool,
    layer: Layer,
    monitors: Vec<Monitor>,
    icons: Vec<Rect>,
    views: HashMap<u32, View>,
    next: u32,
    backgrounds: Vec<(isize, u32)>, // by display
    revealed: Vec<u32>,
    stage: u32,
    controls: u32,
    cards: u32,
    gear: u32,
    record: HWND,
    record_at: [f64; 4],
    volume: Volume,
    sound: Sender<Do>,
    lists: Option<u32>,
    lists_height: f64,
    playlists: Vec<Playlist>,
    lyrics: Sender<Option<Song>>,
    song: Option<Song>, // whose lyrics are shown or looked for
    calendar: Option<u32>,
    feeds: Option<u32>,
    feed_list: Vec<Feed>,
    stale: Vec<String>,
    latest: HashMap<String, Value>,
    sources: Sources,
    shown: Kind,
    live: bool,
    sent: (Option<Track>, bool, bool, Kind),
    look_key: String,
    look_id: u32,
    waiting: Vec<u32>, // backgrounds that are still loading the next picture
    next_show: Option<Value>,
    shown_at: Option<Instant>,
    day: chrono::NaiveDate,
    media: Sender<media::Cmd>,
    agenda: Sender<calendar::Cmd>,
}

impl App {
    fn t(&self, k: &str) -> &'static str {
        strings::text(self.ko, k)
    }
    /// The chosen display, or the main one while the chosen one is away.
    fn home(&self) -> &Monitor {
        let want = self.store.text("display", "");
        self.monitors.iter().find(|m| m.path == want).or_else(|| self.monitors.iter().find(|m| m.at.primary)).unwrap_or(&self.monitors[0])
    }
    fn left(&self) -> bool {
        self.store.text("side", "right") == "left" // Windows puts desktop icons on the left
    }
    fn places(&self) -> Places {
        Places::new(&self.home().at, self.left(), &self.icons)
    }
    fn background(&self) -> &str {
        self.store.text("background", "cover")
    }
    /// The events card needs a calendar, so it is left out until there is one.
    fn shown_cards(&self) -> Vec<&'static str> {
        ["events", "todo", "prs"].into_iter().filter(|c| !self.store.has("hiddenCards", c) && (*c != "events" || !self.feed_list.is_empty())).collect()
    }
    fn settings(&self) -> Value {
        let p = self.places();
        json!({"type": "settings", "background": self.background(), "calendarOn": self.store.flag("calendarOn"), "cardMax": (p.cards.h as f64 / p.scale).floor(), "cards": self.shown_cards(),
            "calMode": self.store.text("calMode", "month"), "firstWeekday": first_weekday(), "knob": true, "lists": true, "lyrics": self.store.flag("lyricsOn")})
    }

    // MARK: Windows
    fn view(&mut self, hwnd: HWND, page: &'static str, r: Rect, scale: f64) -> Result<u32> {
        let id = self.next;
        self.next += 1;
        self.views.insert(id, View::new(hwnd, scale, (r.w, r.h)));
        web::create(&self.env, hwnd, id, page, strings::script(self.ko), move |r| match r {
            Ok(c) => {
                READY.with_borrow_mut(|l| l.push((id, c)));
                wake();
            }
            Err(e) => {
                note(&format!("view {page}: {e}"));
                post(Event::Restart)
            }
        })?;
        Ok(id)
    }
    fn make(&mut self) -> Result<()> {
        let (p, l) = (self.places(), self.layer);
        self.layout_backgrounds()?;
        // Each new window goes to the bottom, so the ones to press come first.
        let g = p.gear(p.stage.w as f64 / p.scale / 2. + 90., 13.);
        self.gear = self.view(desktop::panel(&l, g, true, false)?, "gear", g, p.scale)?;
        let c = p.in_stage((p.stage.w as f64 / p.scale - 470.) / 2., p.stage.h as f64 / p.scale - 82., 470., 82.).unwrap_or(p.stage);
        self.controls = self.view(desktop::panel(&l, c, true, false)?, "controls", c, p.scale)?;
        self.cards = self.view(desktop::panel(&l, p.cards, true, true)?, "panel", p.cards, p.scale)?;
        self.stage = self.view(desktop::panel(&l, p.stage, false, false)?, "stage", p.stage, p.scale)?;
        self.record = desktop::faint(&l)?;
        self.place_calendar()?;
        self.show_cards();
        self.apply_look();
        Ok(())
    }
    /// Makes the windows match the displays and settings. Existing windows are moved, never replaced, so the desktop does not flash.
    fn layout(&mut self) -> Result<()> {
        let p = self.places();
        self.close_lists();
        self.layout_backgrounds()?;
        // The page reports new places for the player and the gear only when they change, so keep them where they are until then.
        let old = self.rect(self.stage);
        for id in [self.controls, self.gear] {
            let (r, s) = (self.rect(id), self.views[&id].scale);
            let m = |v: i32| (v as f64 / s * p.scale).round() as i32;
            self.place(id, Rect { x: p.stage.x + m(r.x - old.x), y: p.stage.y + m(r.y - old.y), w: m(r.w), h: m(r.h) }, p.scale);
        }
        self.place(self.stage, p.stage, p.scale);
        self.place_record();
        let c = self.views[&self.cards].size.1 as f64 / self.views[&self.cards].scale;
        self.place(self.cards, p.card(c), p.scale);
        if let Some(id) = self.calendar { self.place(id, p.calendar, p.scale) }
        self.push(self.settings());
        self.apply_look();
        Ok(())
    }
    fn rect(&self, id: u32) -> Rect {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.views[&id].hwnd, &mut r).ok() };
        Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
    }
    fn place(&mut self, id: u32, r: Rect, scale: f64) {
        if let Some(v) = self.views.get_mut(&id) {
            desktop::place(v.hwnd, r);
            if v.size != (r.w, r.h) || v.scale != scale { v.resize((r.w, r.h), scale) }
        }
    }
    fn layout_backgrounds(&mut self) -> Result<()> {
        let on = self.background() != "own";
        let now: Vec<_> = if on { self.monitors.iter().map(|m| m.at).collect() } else { vec![] };
        let (keep, drop): (Vec<_>, Vec<_>) = std::mem::take(&mut self.backgrounds).into_iter().partition(|b| now.iter().any(|d| d.id == b.0));
        self.backgrounds = keep;
        drop.iter().for_each(|b| self.close(b.1));
        if !drop.is_empty() { desktop::repaint(&self.layer) }
        for d in now {
            if let Some(id) = self.backgrounds.iter().find(|b| b.0 == d.id).map(|b| b.1) {
                desktop::place_background(&self.layer, self.views[&id].hwnd, d.frame);
                self.views.get_mut(&id).unwrap().resize((d.frame.w, d.frame.h), d.scale);
            } else {
                let h = desktop::background(&self.layer, d.frame)?;
                let id = self.view(h, "background", d.frame, d.scale)?;
                self.backgrounds.push((d.id, id));
                timer(T_REVEAL, 4000); // in case the page never reports
            }
        }
        Ok(())
    }
    fn close(&mut self, id: u32) {
        if let Some(v) = self.views.remove(&id) { v.close() }
        self.revealed.retain(|r| *r != id);
    }
    fn reveal(&mut self, id: u32) {
        if let Some(v) = self.views.get(&id).filter(|_| !self.revealed.contains(&id)) {
            desktop::reveal(v.hwnd);
            self.revealed.push(id);
        }
    }
    fn show_cards(&self) {
        let on = !self.shown_cards().is_empty();
        desktop::show(self.views[&self.cards].hwnd, on);
        self.views[&self.cards].show(on);
    }
    /// While the large calendar is open, the centre view keeps just the time and a one-line player.
    fn place_calendar(&mut self) -> Result<()> {
        self.close_lists();
        if let Some(id) = self.calendar.take() { self.close(id) }
        self.push(json!({"type": "picked", "day": 0, "events": []}));
        self.latest.remove("range");
        if self.store.flag("calendarOn") {
            let p = self.places();
            let h = desktop::panel(&self.layer, p.calendar, true, false)?;
            self.calendar = Some(self.view(h, "calendar", p.calendar, p.scale)?);
        }
        self.restack();
        self.push(self.settings());
        Ok(())
    }
    fn restack(&self) {
        let at = |i: u32| self.views[&i].hwnd;
        desktop::stack(self.lists.map(at).into_iter().chain([at(self.gear), self.record, at(self.controls)]).chain(self.calendar.map(at)).chain([at(self.cards), at(self.stage)]));
    }
    fn toggle_calendar(&mut self) -> Result<()> {
        self.store.set("calendarOn", (!self.store.flag("calendarOn")).into());
        self.find_lyrics();
        self.place_calendar()
    }

    // MARK: Background and text colour
    fn apply_look(&mut self) {
        let p = self.places();
        let (key, mode) = (self.store.text("coverKey", "").to_string(), self.background().to_string());
        let day = mode == "sky" && (5..20).contains(&chrono::Local::now().hour());
        let k = format!("{mode} {day} {} {p:?} {key}", self.live);
        if k == self.look_key { return }
        self.look_key = k;
        let span = |r: Rect| (r.x - p.screen.x) as f64 / p.scale..=(r.x + r.w - p.screen.x) as f64 / p.scale;
        let (w, h) = (p.screen.w as f64 / p.scale, p.screen.h as f64 / p.scale);
        let (mut l, mut cover) = (look::Look::default(), String::new());
        match mode.as_str() {
            "own" => l.glass = 0.6,
            "sky" => l.veil = if day { 0.46 } else { 0.2 },
            _ => if let Some((png, img)) = self.store.cover().and_then(|b| Some((image::load_from_memory(&b).ok()?.to_rgb8(), b))).map(|(i, b)| (b, i)) {
                let (cards, stage) = (span(p.cards), span(p.stage));
                let icons = if self.left() { (w - 230.).max(*stage.end())..=w } else { 0.0..=230f64.min(*stage.start()) };
                l = look::solve(&look::grid(&img), (w, h), &look::Zones { cards, stage, icons }, !self.live);
                cover = crate::cover::data_url("png", &png);
            }
        }
        let rgb = |c: look::Rgb| c.map(|v| (v * 255.).round());
        self.look_id += 1;
        let filter = if self.live { [1.1, 1.] } else { [0.65, if l.light { 0.72 } else { 1. }] }; // saturation and brightness
        let m = json!({"type": "look", "id": self.look_id, "cover": cover, "filter": filter, "light": l.light, "veil": l.veil});
        self.next_show = Some(json!({"type": "show", "id": self.look_id, "light": l.light, "ink": rgb(l.ink), "fill": rgb(l.fill), "glass": l.glass}));
        // Every display loads the picture first. Then all pages change together.
        self.waiting = self.backgrounds.iter().map(|b| b.1).collect();
        self.waiting.iter().for_each(|id| self.views[id].send(&m));
        self.latest.insert("look".into(), m);
        if self.waiting.is_empty() { self.show_look() } else { timer(T_SHOW, 1500) }
    }
    fn show_look(&mut self) {
        // When songs are skipped quickly, start at most one change every 0.6 seconds.
        let wait = self.shown_at.map_or(0, |t| 600u128.saturating_sub(t.elapsed().as_millis()));
        if wait > 0 { return timer(T_SHOW, wait as u32) }
        if let Some(m) = self.next_show.take() {
            self.shown_at = Some(Instant::now());
            self.push(m);
        }
    }

    // MARK: Pages
    fn push(&mut self, m: Value) {
        self.views.values().for_each(|v| v.send(&m));
        self.latest.insert(m["type"].as_str().unwrap_or("").into(), m);
    }
    fn page(&mut self, id: u32, m: &Value) -> Result<()> {
        let num = |k: &str| m[k].as_f64().filter(|v| v.is_finite() && v.abs() < 8e15);
        let p = self.places();
        if self.lists == Some(id) { self.lists_page(id, m) }
        match m["cmd"].as_str().unwrap_or("") {
            "ready" => {
                if self.latest.contains_key("music") {
                    self.latest.insert("music".into(), self.sources.message(self.shown, now())); // use the current playback position
                }
                if self.feeds == Some(id) { self.send_feeds() }
                self.latest.values().for_each(|m| self.views[&id].send(m));
            }
            "painted" => {
                note(&format!("painted {id}"));
                self.reveal(id)
            }
            "loaded" if m["id"] == self.look_id && self.waiting.contains(&id) => {
                self.waiting.retain(|w| *w != id);
                if self.waiting.is_empty() { self.show_look() }
            }
            "menu" => post(Event::Menu),
            "saveTodos" if m["todos"].is_array() => {
                self.store.save_todos(&m["todos"]);
                self.latest.insert("todos".into(), json!({"type": "todos", "todos": m["todos"]}));
            }
            "slot" if id == self.stage => {
                if let (Some(x), Some(y), Some(w), Some(h)) = (num("x"), num("y"), num("w"), num("h")) {
                    if let Some(r) = p.in_stage(x, y, w, h) { self.place(self.controls, r, p.scale) }
                    self.place_lists();
                }
            }
            "record" if id == self.stage => if let (Some(cx), Some(cy), Some(r), Some(left)) = (num("cx"), num("cy"), num("r"), num("left")) {
                self.record_at = [cx, cy, r, left];
                self.place_record();
            },
            "lists" => self.toggle_lists()?,
            "closeLists" => self.close_lists(),
            "gear" if id == self.stage => if let (Some(x), Some(y)) = (num("x"), num("y")) { self.place(self.gear, p.gear(x, y), p.scale) },
            // The card window is only as tall as its content, so the rest of the desktop stays clickable.
            "size" if id == self.cards => if let Some(h) = num("h") { self.place(id, p.card(h), p.scale) },
            "pickDay" if Some(id) == self.calendar && m["events"].is_array() => self.push(json!({"type": "picked", "day": m["day"], "events": m["events"]})),
            "pickToday" => if let Some(c) = self.calendar { self.views[&c].send(&json!({"type": "today"})) },
            "playMusic" => {
                if self.shown == Kind::Other && self.sources.other.is_some() || self.sources.spotify.is_some() {
                    self.media.send(media::Cmd::Toggle(self.shown)).ok();
                } else {
                    open("spotify:");
                    self.media.send(media::Cmd::StartSpotify).ok();
                }
            }
            "getSpotify" => open("https://www.spotify.com/download/windows/"),
            "playpause" => self.press(media::Cmd::Toggle(self.shown)),
            "next" => self.press(media::Cmd::Next(self.shown)),
            "prev" => self.press(media::Cmd::Prev(self.shown)),
            "shuffle" => if let Some(on) = m["on"].as_bool() { self.press(media::Cmd::Shuffle(self.shown, on)); },
            "seek" => if let Some(ms) = num("ms") { self.media.send(media::Cmd::Seek(self.shown, ms)).ok(); },
            "refreshPRs" => self.refresh_prs(),
            "openPR" => if let Some(u) = m["url"].as_str().filter(|u| prs::is_link(u)) { open(u) },
            "getGH" => open("https://cli.github.com"),
            "openCalendar" => match self.feed_list.first().map(|f| calendar::host(&f.url).to_ascii_lowercase()) {
                Some(h) if h == "google.com" || h.ends_with(".google.com") => open("https://calendar.google.com/"),
                Some(h) if h == "outlook.live.com" => open("https://outlook.live.com/calendar/"),
                Some(h) if h.ends_with(".office365.com") || h.ends_with(".office.com") => open("https://outlook.office.com/calendar/"),
                Some(h) if h.ends_with(".icloud.com") => open("https://www.icloud.com/calendar/"),
                _ => self.open_feeds()?,
            },
            "openCalendarPrivacy" => self.open_feeds()?,
            "calMode" => if let Some(c) = m["mode"].as_str().filter(|c| ["month", "week"].contains(c)) { self.store.set("calMode", c.into()) },
            "closeCalendar" if self.store.flag("calendarOn") => self.toggle_calendar()?,
            "toggleCalendarView" => self.toggle_calendar()?,
            "range" => if let (Some(a), Some(b)) = (num("start"), num("end")) {
                if b > a { self.agenda.send(calendar::Cmd::Range(a as i64, b.min(a + 62. * 86_400_000.) as i64)).ok(); }
            },
            "addFeed" => { self.agenda.send(calendar::Cmd::Add(m["url"].as_str().unwrap_or("").into())).ok(); }
            "removeFeed" => {
                self.feed_list.retain(|f| f.id != m["id"]);
                self.feeds_changed();
            }
            _ => {}
        }
        Ok(())
    }

    // MARK: Music
    /// Lyrics for the song on screen, unless they are turned off or the large calendar covers them.
    fn find_lyrics(&mut self) {
        let on = self.store.flag("lyricsOn") && self.live && !self.store.flag("calendarOn");
        let song = self.sources.track(self.shown).filter(|_| on)
            .map(|t| Song { title: t.title.clone(), artist: t.artist.clone(), album: t.album.clone(), seconds: (t.duration / 1000.).round() as i64, video: self.shown == Kind::Other });
        if song == self.song { return }
        self.song = song.clone();
        self.push(json!({"type": "lyrics", "lines": []}));
        self.lyrics.send(song).ok();
    }
    fn show_music(&mut self) {
        self.shown = self.sources.pick();
        self.live = self.sources.live(self.shown, now());
        self.find_lyrics(); // first, so that lines of the song before never meet the new position
        let t = self.sources.track(self.shown).cloned();
        // The message includes the cover and is large, so send it only when something changed.
        let s = (t, self.live, self.sources.installed, self.shown);
        if s != self.sent || !self.latest.contains_key("music") {
            self.push(self.sources.message(self.shown, now()));
            self.sent = s;
        }
        // The last cover is also used when nothing plays and after a restart.
        if let Some(t) = self.sent.0.as_ref().filter(|t| self.live && !t.small.is_empty() && t.cover_key != self.store.text("coverKey", "")) {
            self.store.save_cover(&t.small, &t.cover_key);
        }
        self.apply_look();
    }
    fn refresh_prs(&self) {
        if !self.store.has("hiddenCards", "prs") && !PRS_BUSY.swap(true, Ordering::Relaxed) {
            std::thread::spawn(|| {
                let m = prs::load();
                PRS_BUSY.store(false, Ordering::Relaxed);
                post(Event::Prs(m));
            });
        }
    }

    // MARK: Calendar addresses
    fn open_feeds(&mut self) -> Result<()> {
        if let Some(v) = self.feeds.and_then(|id| self.views.get(&id)) {
            unsafe { let _ = SetForegroundWindow(v.hwnd); }
            return Ok(());
        }
        let m = self.home().at;
        let h = desktop::plain(self.t("feedsTitle"), &m)?;
        let (w, hh) = desktop::inside(h);
        self.feeds = Some(self.view(h, "feeds", Rect { x: 0, y: 0, w, h: hh }, m.scale)?);
        Ok(())
    }
    /// The pages get the site of each address, never the address itself.
    fn send_feeds(&self) {
        if let Some(v) = self.feeds.and_then(|id| self.views.get(&id)) {
            let l: Vec<_> = self.feed_list.iter().map(|f| json!({"id": f.id, "name": f.name, "color": f.color, "host": calendar::host(&f.url), "stale": self.stale.contains(&f.id)})).collect();
            v.send(&json!({"type": "feeds", "feeds": l}));
        }
    }
    fn feeds_changed(&mut self) {
        self.store.save_feeds(&self.feed_list);
        self.agenda.send(calendar::Cmd::Feeds(self.feed_list.clone())).ok();
        self.send_feeds();
        self.push(self.settings());
        self.show_cards();
    }
    fn feed_checked(&mut self, r: std::result::Result<(String, String, String), &'static str>) {
        let error = match r {
            Ok((url, name, color)) => {
                let n = self.feed_list.len();
                let name = if name.is_empty() { self.t("calendar").into() } else { name };
                let color = if color.is_empty() { calendar::color(n).into() } else { color };
                self.feed_list.push(Feed { id: format!("{:x}", now() as u64), url, name, color, hidden: false });
                self.feeds_changed();
                None
            }
            Err(e) => Some(e),
        };
        if let Some(v) = self.feeds.and_then(|id| self.views.get(&id)) { v.send(&json!({"type": "feedResult", "error": error})) }
    }

    // MARK: Events
    fn handle(&mut self, e: Event) -> Result<()> {
        match e {
            Event::Page(id, m) if self.views.contains_key(&id) => self.page(id, &m)?,
            Event::Reload(id) => if let Some(v) = self.views.get(&id) { v.reload() },
            Event::Music { spotify, other, installed } => {
                self.sources.set(spotify, other, installed, now());
                self.show_music();
            }
            Event::Calendar(m) if m["type"] == "range" => {
                // Only the calendar view that asked can use it.
                if let Some(id) = self.calendar { self.views[&id].send(&m) }
            }
            Event::Calendar(m) => self.push(m),
            Event::FeedChecked(r) => self.feed_checked(r),
            Event::Stale(l) => { self.stale = l; self.send_feeds(); }
            Event::Prs(m) => {
                // After a failure, keep the last list and mark it as out of date.
                let old = self.latest.get("prs").filter(|o| m["state"] == "error" && o["state"] == "ok").cloned();
                self.push(match old { Some(mut o) => { o["stale"] = true.into(); o } None => m });
            }
            Event::Mouse(m) => self.mouse(m),
            Event::VolumeRead(n, v) => { self.volume.answer(n, v); self.volume_changed() }
            Event::VolumeSet => {
                self.volume.written();
                for d in self.volume.todo.drain(..) { self.sound.send(d).ok(); }
            }
            Event::ListNamed(id, p) => self.list_named(id, p),
            Event::Lyrics(s, l) => if self.song == Some(s) { self.push(json!({"type": "lyrics", "lines": l})) },
            Event::Timer(T_LISTS) => self.watch_lists(),
            Event::ListStarted(id) => if self.lists == Some(id) { self.close_lists() },
            Event::Icons(l) => {
                let old = self.places();
                self.icons = l;
                let new = self.places();
                note(&format!("{} icons, cards at {}", self.icons.len(), new.cards.x));
                if new != old { self.layout()? }
            }
            Event::Timer(T_PRS) => self.refresh_prs(),
            Event::Timer(T_TICK) => self.tick(),
            Event::Timer(T_WAKE) | Event::Woke => {
                if matches!(e, Event::Woke) { timer(T_WAKE, 8000) } else { // give the network time to reconnect
                    self.refresh_prs();
                    self.agenda.send(calendar::Cmd::Refresh).ok();
                }
            }
            Event::Timer(T_SHOW) => self.show_look(),
            Event::Timer(T_REVEAL) => for (_, id) in self.backgrounds.clone() { self.reveal(id) },
            // Windows also reports changes when nothing we use has changed, and often several in a row.
            Event::Displays => timer(T_DISPLAYS, 400),
            Event::Timer(T_DISPLAYS) => {
                let m = desktop::monitors();
                if !m.is_empty() && m != self.monitors {
                    self.monitors = m;
                    self.layout()?;
                }
            }
            // Also sent when the main display's scale changes. If Explorer really restarted, our windows went with it.
            Event::Explorer => if self.broken() { restart() } else { tray(true, self.ko) },
            Event::Resized => if let Some(v) = self.feeds.and_then(|id| self.views.get_mut(&id)) {
                let (size, dpi) = (desktop::inside(v.hwnd), unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(v.hwnd) });
                v.resize(size, dpi as f64 / 96.);
            },
            Event::FeedsClosed => if let Some(id) = self.feeds.take() { self.close(id) },
            Event::Restart => restart(),
            _ => {}
        }
        Ok(())
    }
    fn broken(&self) -> bool {
        self.views.values().any(|v| !desktop::alive(v.hwnd)) || !desktop::alive(self.record) || !desktop::alive(self.layer.host)
    }
    fn tick(&mut self) {
        if self.broken() { restart() }
        self.show_music(); // goes idle 5 minutes after a pause
        let today = chrono::Local::now().date_naive();
        if today != self.day {
            self.day = today;
            self.agenda.send(calendar::Cmd::Show).ok();
        }
    }

    // MARK: Menu
    fn menu(&self) -> Result<HMENU> {
        unsafe {
            let m = CreatePopupMenu()?;
            let add = |to: HMENU, id: usize, text: &str, on: bool| AppendMenuW(to, if on { MF_CHECKED } else { MF_STRING }, id, &HSTRING::from(text.replace('&', "&&")));
            let sub = |text: &str| -> Result<HMENU> {
                let s = CreatePopupMenu()?;
                AppendMenuW(m, MF_POPUP, s.0 as usize, &HSTRING::from(text))?;
                Ok(s)
            };
            let s = sub(self.t("background"))?;
            for (i, k) in BACKGROUNDS.iter().enumerate() { add(s, 100 + i, self.t(k.1), self.background() == k.0)? }
            let s = sub(self.t("position"))?;
            add(s, 110, self.t("left"), self.left())?;
            add(s, 111, self.t("right"), !self.left())?;
            if self.monitors.len() > 1 {
                let (s, want) = (sub(self.t("monitor"))?, self.store.text("display", ""));
                add(s, 300, self.t("monitorMain"), !self.monitors.iter().any(|m| m.path == want))?;
                for (i, d) in self.monitors.iter().enumerate() { add(s, 301 + i, &d.name, d.path == want)? }
            }
            let s = sub(self.t("cards"))?;
            for (i, k) in CARDS.iter().enumerate() { add(s, 130 + i, self.t(k), !self.store.has("hiddenCards", k))? }
            if !self.feed_list.is_empty() {
                let s = sub(self.t("calendars"))?;
                for (i, f) in self.feed_list.iter().enumerate() { add(s, 200 + i, &f.name, !f.hidden)? }
            }
            add(m, 120, self.t("bigCalendar"), self.store.flag("calendarOn"))?;
            add(m, 121, self.t("lyrics"), self.store.flag("lyricsOn"))?;
            add(m, 140, self.t("calendarSetup"), false)?;
            AppendMenuW(m, MF_SEPARATOR, 0, None)?;
            add(m, 150, self.t("login"), autostart(None))?;
            add(m, 151, self.t("quit"), false)?;
            Ok(m)
        }
    }
    fn choose(&mut self, id: usize) -> Result<()> {
        match id {
            100..=102 => { self.store.set("background", BACKGROUNDS[id - 100].0.into()); self.layout()? }
            110 | 111 => { self.store.set("side", (if id == 110 { "left" } else { "right" }).into()); self.layout()? }
            120 => self.toggle_calendar()?,
            121 => {
                self.store.set("lyricsOn", (!self.store.flag("lyricsOn")).into());
                self.push(self.settings());
                self.find_lyrics();
            }
            130..=132 => {
                self.store.toggle("hiddenCards", CARDS[id - 130]);
                self.push(self.settings());
                self.show_cards();
                self.refresh_prs();
                // The card stays away without a calendar, so ask for one.
                if id == 130 && self.feed_list.is_empty() && !self.store.has("hiddenCards", "events") { self.open_feeds()? }
            }
            140 => self.open_feeds()?,
            150 => { autostart(Some(!autostart(None))); }
            151 => unsafe { PostQuitMessage(0) },
            200..=299 => if let Some(f) = self.feed_list.get_mut(id - 200) { f.hidden = !f.hidden; self.feeds_changed() },
            300.. => {
                let path = if id == 300 { String::new() } else { self.monitors.get(id - 301).map(|m| m.path.clone()).unwrap_or_default() };
                self.store.set("display", path.into());
                self.layout()?;
            }
            _ => {}
        }
        Ok(())
    }
}
const BACKGROUNDS: [(&str, &str); 3] = [("cover", "bgCover"), ("sky", "bgSky"), ("own", "bgOwn")];
const CARDS: [&str; 3] = ["events", "todo", "prs"];

// MARK: Windows services
fn main_window() -> HWND {
    HWND(WINDOW.load(Ordering::Relaxed) as _)
}
fn timer(id: usize, ms: u32) {
    unsafe { SetTimer(Some(main_window()), id, ms, None) };
}
fn open(what: &str) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) };
}
fn korean() -> bool {
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x12 }
}
/// 1 is Sunday, as on the Mac.
fn first_weekday() -> u32 {
    let mut b = [0u16; 4];
    unsafe { GetLocaleInfoEx(None, LOCALE_IFIRSTDAYOFWEEK, Some(&mut b)) };
    let monday0 = (b[0] as u32).wrapping_sub(48);
    if monday0 < 7 { (monday0 + 1) % 7 + 1 } else { 1 }
}
fn tray(on: bool, ko: bool) {
    unsafe {
        let mut d = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: main_window(), uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, ..Default::default() };
        d.hIcon = LoadIconW(Some(desktop::instance()), PCWSTR(1 as _)).unwrap_or_default();
        for (a, b) in d.szTip.iter_mut().zip(strings::text(ko, "app").encode_utf16()) { *a = b }
        if !on || !Shell_NotifyIconW(NIM_ADD, &d).as_bool() { let _ = Shell_NotifyIconW(if on { NIM_MODIFY } else { NIM_DELETE }, &d); }
    }
}
/// Reads "open at sign-in", or changes it.
fn autostart(set: Option<bool>) -> bool {
    let (key, name) = (w!(r"Software\Microsoft\Windows\CurrentVersion\Run"), w!("Tunepaper"));
    let Ok(exe) = std::env::current_exe() else { return false };
    let v: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
    unsafe {
        match set {
            Some(true) => { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2); }
            Some(false) => { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name); }
            None => {}
        }
        let (mut b, mut n) = ([0u16; 1024], 2048u32);
        RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)).is_ok() && b[..(n as usize / 2).min(1024)] == v[..]
    }
}
/// Starts a new copy, which waits until this one has gone.
fn restart() -> ! {
    note("restart");
    // Do not loop if something keeps failing.
    let quick = STARTED.elapsed().map_or(true, |d| d.as_secs() < 20);
    let again = std::env::args().filter_map(|a| a.strip_prefix("--again=").and_then(|n| n.parse::<u32>().ok())).next().unwrap_or(0);
    let n = if quick { again + 1 } else { 0 };
    if n < 4 {
        if let Ok(exe) = std::env::current_exe() { std::process::Command::new(exe).arg(format!("--again={n}")).spawn().ok(); }
    }
    spotify::stop();
    tray(false, false);
    std::process::exit(1)
}
static STARTED: std::sync::LazyLock<SystemTime> = std::sync::LazyLock::new(SystemTime::now);
fn say(ko: bool, key: &str, style: MESSAGEBOX_STYLE) -> bool {
    unsafe { MessageBoxW(None, &HSTRING::from(strings::text(ko, key)), w!("Tunepaper"), style) == IDYES }
}

unsafe extern "system" fn main_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    static TASKBAR: std::sync::LazyLock<u32> = std::sync::LazyLock::new(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    match m {
        WM_EVENTS => drain(),
        WM_TIMER => {
            if ![T_TICK, T_PRS].contains(&w.0) { KillTimer(Some(h), w.0).ok(); }
            post(Event::Timer(w.0));
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => post(Event::Displays),
        WM_POWERBROADCAST if w.0 == 18 /* PBT_APMRESUMEAUTOMATIC */ => post(Event::Woke),
        WM_TRAY if [WM_LBUTTONUP, WM_RBUTTONUP].contains(&(l.0 as u32)) => post(Event::Menu),
        WM_CLOSE => PostQuitMessage(0),
        _ if m == *TASKBAR => post(Event::Explorer),
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
unsafe extern "system" fn feeds_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_SIZE => post(Event::Resized),
        WM_DPICHANGED => {
            let r = *(l.0 as *const RECT);
            SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE).ok();
            post(Event::Resized);
        }
        WM_CLOSE => { post(Event::FeedsClosed); return LRESULT(0) }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
/// Handles waiting events one at a time. A window message can arrive while one is being handled; then the rest waits.
fn drain() {
    let (ask, more) = APP.with(|app| {
        let Ok(mut a) = app.try_borrow_mut() else { return (false, false) };
        let Some(a) = a.as_mut() else { return (false, false) };
        for (id, c) in READY.with_borrow_mut(std::mem::take) {
            match a.views.get_mut(&id) {
                Some(v) => { v.attach(c); if a.feeds == Some(id) { v.focus() } }
                None => { unsafe { c.Close().ok() }; }
            }
        }
        while let Some(e) = { let e = EVENTS.lock().unwrap().pop_front(); e } {
            if matches!(e, Event::Menu) { return (true, true) }
            if let Err(e) = a.handle(e) {
                note(&format!("event: {e}"));
                if a.broken() { restart() }
            }
        }
        (false, !READY.with_borrow(|r| r.is_empty()))
    });
    if ask { menu() }
    if more { wake() }
}
/// Shows the menu without holding the app, because music and other events keep arriving while it is open.
fn menu() {
    thread_local!(static OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    let Some(Ok(m)) = (!OPEN.get()).then(|| APP.with_borrow(|a| a.as_ref().unwrap().menu())) else { return };
    OPEN.set(true);
    let id = unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p).ok();
        let _ = SetForegroundWindow(main_window());
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, main_window(), None);
        DestroyMenu(m).ok();
        id.0 as usize
    };
    OPEN.set(false);
    APP.with_borrow_mut(|a| a.as_mut().unwrap().choose(id).ok());
}

pub fn run() {
    let _ = *STARTED;
    let ko = korean();
    std::panic::set_hook(Box::new(|p| note(&format!("panic: {p}"))));
    note(&format!("start, korean {ko}"));
    unsafe {
        let lock = CreateMutexW(None, false, w!("Local\\Tunepaper")).unwrap_or_default();
        let wait = if std::env::args().any(|a| a.starts_with("--again=")) { 10_000 } else { 0 };
        if WaitForSingleObject(lock, wait) == WAIT_TIMEOUT { return }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        desktop::register(Some(main_proc), Some(feeds_proc), Some(record::record_proc));
        // Hidden, but not message-only, so that it still hears about displays, sleep and Explorer.
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW, MAIN, w!("Tunepaper"), WS_POPUP, 0, 0, 0, 0, None, None, Some(desktop::instance()), None) else { return };
        WINDOW.store(h.0 as isize, Ordering::Relaxed);
        let made = web::environment(move |env| {
            let env = match env {
                Ok(e) => e,
                Err(e) => { note(&format!("environment: {e}")); return PostQuitMessage(2) }
            };
            if let Err(e) = begin(env, ko) { note(&format!("begin: {e}")); PostQuitMessage(3) }
        });
        let mut m = MSG::default();
        if made.is_ok() {
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        spotify::stop();
        tray(false, ko);
        if let Some(a) = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take())) {
            a.views.values().for_each(|v| v.close());
            desktop::repaint(&a.layer);
        }
        if made.is_err() || m.wParam.0 == 2 {
            if say(ko, "noWebView", MB_YESNO | MB_ICONWARNING) { open("https://developer.microsoft.com/microsoft-edge/webview2/consumer/") }
        } else if m.wParam.0 == 3 {
            say(ko, "noDesktop", MB_OK | MB_ICONWARNING);
        }
    }
}
fn begin(env: ICoreWebView2Environment, ko: bool) -> Result<()> {
    let store = Store::open();
    let (layer, monitors) = (desktop::layer().ok_or(E_FAIL)?, desktop::monitors());
    if monitors.is_empty() { return Err(E_FAIL.into()) }
    note(&format!("{layer:?} {monitors:?}"));
    let (feeds, playlists) = (store.feeds(), store.playlists());
    let todos = json!({"type": "todos", "todos": store.todos()});
    let mut a = App {
        env, store, ko, layer, monitors, icons: vec![], views: HashMap::new(), next: 1, backgrounds: vec![], revealed: vec![], stage: 0, controls: 0, cards: 0, gear: 0, record: HWND::default(), record_at: [0.; 4], volume: Volume::default(), sound: sound::start(), lists: None, lists_height: 0., playlists, lyrics: lyrics::start(), song: None, calendar: None, feeds: None,
        feed_list: feeds.clone(), stale: vec![], latest: HashMap::from([("todos".into(), todos)]), sources: Sources::default(), shown: Kind::Spotify, live: false,
        sent: (None, false, false, Kind::Spotify), look_key: String::new(), look_id: 0, waiting: vec![], next_show: None, shown_at: None, day: chrono::Local::now().date_naive(), media: media::start(), agenda: calendar::start(),
    };
    a.sources.installed = true; // until the first check
    a.make()?;
    icons::start();
    a.agenda.send(calendar::Cmd::Feeds(feeds)).ok();
    a.refresh_prs();
    APP.set(Some(a));
    tray(true, ko);
    timer(T_TICK, 10_000);
    timer(T_PRS, 300_000);
    wake();
    Ok(())
}
