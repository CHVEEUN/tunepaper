//! Reads and controls what is playing through the Windows media controls, the same service as the volume pop-up.
use super::{post, Event};
use crate::{cover, sources::{Kind, Track}};
use std::{sync::{mpsc::{channel, Receiver, RecvTimeoutError, Sender}, Arc}, time::{Duration, Instant}};
use windows::{core::{Result, HSTRING}, Foundation::Uri, Media::Control::*, Storage::Streams::{Buffer, DataReader, InputStreamOptions}, System::{LaunchQuerySupportStatus, LaunchQuerySupportType, Launcher},
    Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED}};

pub enum Cmd {
    Toggle(Kind),
    Next(Kind),
    Prev(Kind),
    Seek(Kind, f64),
    Shuffle(Kind, bool),
    /// Starts Spotify and plays when it is ready.
    StartSpotify,
}
type Session = GlobalSystemMediaTransportControlsSession;
type Manager = GlobalSystemMediaTransportControlsSessionManager;

pub fn start() -> Sender<Cmd> {
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).ok();
        Media::default().run(rx);
    });
    tx
}

/// Remembers a song's cover, so that the picture is read only around a song change.
#[derive(Default)]
struct Art {
    song: String,
    since: Option<Instant>,
    raw: u64,
    url: String,
    key: String,
    small: Arc<[u8]>,
}
#[derive(Default)]
struct Media {
    art: [Art; 2],
    other: String, // the app shown last
    ids: [Option<Session>; 2],
    installed: Option<(Instant, bool)>,
    play_by: Option<Instant>,
}
fn is_spotify(app: &str) -> bool {
    app.to_ascii_lowercase().contains("spotify")
}

impl Media {
    fn run(&mut self, rx: Receiver<Cmd>) {
        let mut manager: Option<Manager> = None;
        let mut wait = Duration::ZERO;
        loop {
            match rx.recv_timeout(wait) {
                Ok(c) => {
                    self.control(c).ok();
                    wait = Duration::from_millis(150); // let the app react, then read it again
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            wait = Duration::from_secs(1);
            if manager.is_none() {
                manager = Manager::RequestAsync().and_then(|o| o.join()).ok();
            }
            if let Some(m) = &manager {
                if let Err(e) = self.read(m) {
                    super::note(&format!("media: {e}"));
                    manager = None;
                }
            }
        }
    }
    fn read(&mut self, m: &Manager) -> Result<()> {
        let list: Vec<(String, Session)> = m.GetSessions()?.into_iter().filter_map(|s| Some((s.SourceAppUserModelId().ok()?.to_string(), s))).collect();
        let playing = |s: &Session| s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|p| p == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
        let spotify = list.iter().filter(|x| is_spotify(&x.0)).max_by_key(|x| playing(&x.1)).cloned();
        // What is playing, then what was shown last, then what Windows considers current.
        let current = m.GetCurrentSession().and_then(|s| s.SourceAppUserModelId()).map(|s| s.to_string()).unwrap_or_default();
        let mut others: Vec<_> = list.into_iter().filter(|x| !is_spotify(&x.0)).collect();
        others.sort_by_key(|x| (!playing(&x.1), x.0 != self.other, x.0 != current));
        let a = spotify.as_ref().and_then(|(app, s)| self.track(0, app, s).ok().flatten());
        let mut b = None;
        self.ids = [spotify.map(|x| x.1), None];
        for (app, s) in others {
            if let Ok(Some(t)) = self.track(1, &app, &s) {
                (b, self.other, self.ids[1]) = (Some(t), app, Some(s));
                break;
            }
        }
        if let Some(by) = self.play_by {
            if a.as_ref().is_some_and(|t| t.playing) || Instant::now() > by {
                self.play_by = None;
            } else if let Some(s) = &self.ids[0] {
                s.TryPlayAsync()?.join().ok();
            }
        }
        let installed = a.is_some() || self.is_installed();
        post(Event::Music { spotify: a, other: b, installed });
        Ok(())
    }
    fn is_installed(&mut self) -> bool {
        if let Some((t, v)) = self.installed {
            if t.elapsed() < Duration::from_secs(30) {
                return v;
            }
        }
        let ask = || -> Result<bool> {
            let u = Uri::CreateUri(&HSTRING::from("spotify:"))?;
            Ok(Launcher::QueryUriSupportAsync(&u, LaunchQuerySupportType::Uri)?.join()? == LaunchQuerySupportStatus::Available)
        };
        let v = ask().unwrap_or(true);
        self.installed = Some((Instant::now(), v));
        v
    }
    fn track(&mut self, slot: usize, app: &str, s: &Session) -> Result<Option<Track>> {
        use GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;
        let info = s.GetPlaybackInfo()?;
        let status = info.PlaybackStatus()?;
        if status == Status::Closed || status == Status::Opened {
            return Ok(None);
        }
        let p = s.TryGetMediaPropertiesAsync()?.join()?;
        let text = |v: Result<HSTRING>| v.map(|h| h.to_string().chars().take(300).collect::<String>()).unwrap_or_default();
        let mut t = Track { app: app.into(), title: text(p.Title()), artist: text(p.Artist()), album: text(p.AlbumTitle()), playing: status == Status::Playing || status == Status::Changing, rate: 1., ..Default::default() };
        if t.title.is_empty() {
            return Ok(None);
        }
        let c = info.Controls()?;
        let toggle = if t.playing { c.IsPauseEnabled() } else { c.IsPlayEnabled() }.unwrap_or(false) || c.IsPlayPauseToggleEnabled().unwrap_or(false);
        t.can = [c.IsPreviousEnabled().unwrap_or(false), toggle, c.IsNextEnabled().unwrap_or(false), c.IsPlaybackPositionEnabled().unwrap_or(false)];
        // Only for Spotify, as on the Mac. It cannot be changed in some lists or without Premium.
        if slot == 0 && c.IsShuffleEnabled().unwrap_or(false) { t.shuffle = info.IsShuffleActive().and_then(|v| v.Value()).ok() }
        if let Ok(r) = info.PlaybackRate().and_then(|r| r.Value()) {
            if r > 0. && r <= 16. { t.rate = r }
        }
        if let Ok(l) = s.GetTimelineProperties() {
            let ms = |v: i64| v as f64 / 10_000.; // Windows counts in 100 ns
            let begin = l.StartTime().map_or(0, |v| v.Duration);
            t.duration = ms(l.EndTime().map_or(0, |v| v.Duration) - begin).max(0.);
            t.elapsed = ms(l.Position().map_or(0, |v| v.Duration) - begin).max(0.);
            t.stamp = (ms(l.LastUpdatedTime().map_or(0, |v| v.UniversalTime)) - 11_644_473_600_000.).max(0.); // since 1601
            if t.duration > 360_000_000. { t.duration = 0. } // endless, such as a live stream
        }
        self.artwork(slot, &mut t, || {
            let st = p.Thumbnail()?.OpenReadAsync()?.join()?;
            let n = st.Size()?.min(20_000_000) as u32;
            let b = st.ReadAsync(&Buffer::Create(n)?, n, InputStreamOptions::None)?.join()?;
            let mut v = vec![0; b.Length()? as usize];
            DataReader::FromBuffer(&b)?.ReadBytes(&mut v)?;
            Ok(v)
        });
        Ok(Some(t))
    }
    /// Right after a song change Windows may still give the previous cover or none, so look again for a few seconds.
    fn artwork(&mut self, slot: usize, t: &mut Track, read: impl Fn() -> Result<Vec<u8>>) {
        let song = [&*t.app, &*t.title, &*t.artist].join("\n");
        let a = &mut self.art[slot];
        if a.song != song {
            (a.song, a.since) = (song, Some(Instant::now()));
        }
        if let Some(s) = a.since {
            let late = s.elapsed() > Duration::from_secs(6);
            match read() {
                Ok(v) if !v.is_empty() => {
                    let raw = cover::hash(&v);
                    if raw != a.raw {
                        a.raw = raw;
                        match cover::read(&v, slot == 0) {
                            Some(c) => (a.url, a.key, a.small) = (c.url, c.key, c.small.into()),
                            None => (a.url, a.key, a.small) = Default::default(),
                        }
                    }
                }
                _ if late => (a.raw, a.url, a.key, a.small) = Default::default(),
                _ => {}
            }
            if late { a.since = None }
        }
        (t.cover, t.cover_key, t.small) = (a.url.clone(), a.key.clone(), a.small.clone());
    }
    fn control(&mut self, c: Cmd) -> Result<()> {
        let get = |k: Kind| self.ids[k as usize].clone();
        match c {
            Cmd::Toggle(k) => if let Some(s) = get(k) { s.TryTogglePlayPauseAsync()?.join()?; },
            Cmd::Next(k) => if let Some(s) = get(k) { s.TrySkipNextAsync()?.join()?; },
            Cmd::Prev(k) => if let Some(s) = get(k) { s.TrySkipPreviousAsync()?.join()?; },
            Cmd::Seek(k, ms) => if let Some(s) = get(k) {
                let begin = s.GetTimelineProperties()?.StartTime()?.Duration;
                s.TryChangePlaybackPositionAsync(begin + (ms.max(0.) * 10_000.) as i64)?.join()?;
            },
            Cmd::Shuffle(k, on) => if let Some(s) = get(k) { s.TryChangeShuffleActiveAsync(on)?.join()?; },
            Cmd::StartSpotify => self.play_by = Some(Instant::now() + Duration::from_secs(20)),
        }
        Ok(())
    }
}
