//! What Windows reports as playing, and which app to show.
use serde_json::{json, Value};

pub const MINUTES_5: f64 = 300_000.;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub duration: f64, // all times in ms
    pub elapsed: f64,
    pub stamp: f64, // when elapsed was true (Unix time); 0 if unknown
    pub rate: f64,
    pub cover: String,
    pub cover_key: String,
    pub small: std::sync::Arc<[u8]>, // PNG of the cover, for the background
    pub can: [bool; 4], // previous, play or pause, next, seek
    pub shuffle: Option<bool>, // None if it cannot be changed
}
impl Track {
    pub fn position(&self, now: f64) -> f64 {
        let moved = if self.playing && self.stamp > 0. { (now - self.stamp).max(0.) * self.rate } else { 0. };
        let p = (self.elapsed + moved).max(0.);
        if self.duration > 0. { p.min(self.duration) } else { p }
    }
    fn message(&self, now: f64) -> Value {
        json!({"type": "music", "state": if self.playing { "playing" } else { "paused" }, "name": self.title, "artist": self.artist, "album": self.album,
            "artwork": self.cover, "duration": self.duration.round(), "position": self.position(now).round(), "rate": self.rate, "shuffle": self.shuffle,
            "can": {"prev": self.can[0], "toggle": self.can[1], "next": self.can[2], "seek": self.duration > 0. && self.can[3]}})
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Spotify,
    Other,
}

/// Spotify if playing, then another app if playing, then whichever played last.
#[derive(Default)]
pub struct Sources {
    pub spotify: Option<Track>,
    pub other: Option<Track>,
    pub installed: bool,
    recent: Kind,
    paused: [Option<f64>; 2],
    gap: Option<f64>,
}
impl Sources {
    pub fn set(&mut self, spotify: Option<Track>, other: Option<Track>, installed: bool, now: f64) {
        self.installed = installed;
        let wait = |p: &mut Option<f64>, t: &Option<Track>| match t {
            Some(t) if !t.playing => *p = p.or(Some(now)),
            _ => *p = None,
        };
        // Spotify can disappear for a moment, such as while moving playback to another device. Keep the song until that lasts 3 seconds.
        let gone = spotify.is_none() && self.spotify.is_some();
        if gone && now - *self.gap.get_or_insert(now) < 3000. {
        } else {
            self.gap = None;
            wait(&mut self.paused[0], &spotify);
            self.spotify = spotify;
        }
        wait(&mut self.paused[1], &other);
        self.other = other;
    }
    pub fn pick(&mut self) -> Kind {
        let playing = |t: &Option<Track>| t.as_ref().is_some_and(|t| t.playing);
        if playing(&self.spotify) {
            self.recent = Kind::Spotify;
        } else if playing(&self.other) {
            self.recent = Kind::Other;
        } else if self.other.is_some() && (self.recent == Kind::Other || self.spotify.is_none()) {
            return Kind::Other;
        } else {
            return Kind::Spotify;
        }
        self.recent
    }
    pub fn track(&self, k: Kind) -> Option<&Track> {
        if k == Kind::Spotify { self.spotify.as_ref() } else { self.other.as_ref() }
    }
    /// Is it playing, or paused for less than 5 minutes?
    pub fn live(&self, k: Kind, now: f64) -> bool {
        self.track(k).is_some_and(|t| t.playing || self.paused[k as usize].is_some_and(|p| now - p < MINUTES_5))
    }
    pub fn message(&self, k: Kind, now: f64) -> Value {
        let mut m = match self.track(k) {
            Some(t) => t.message(now),
            None => json!({"type": "music", "state": if self.installed { "stopped" } else { "missing" }}),
        };
        m["view"] = json!(if self.live(k, now) { "now" } else { "idle" });
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(playing: bool) -> Option<Track> {
        Some(Track { title: "a".into(), playing, duration: 1000., elapsed: 100., stamp: 1000., rate: 1., can: [true; 4], ..Default::default() })
    }
    #[test]
    fn picks_what_is_playing_then_what_played_last() {
        let mut s = Sources::default();
        s.set(t(true), t(true), true, 0.);
        assert_eq!(s.pick(), Kind::Spotify);
        s.set(t(false), t(true), true, 1.);
        assert_eq!(s.pick(), Kind::Other);
        s.set(t(false), t(false), true, 2.);
        assert_eq!(s.pick(), Kind::Other);
        s.set(t(false), None, true, 3.);
        assert_eq!(s.pick(), Kind::Spotify);
    }
    #[test]
    fn goes_idle_after_five_minutes_of_pause() {
        let mut s = Sources::default();
        s.set(t(false), None, true, 1000.);
        s.set(t(false), None, true, 2000.);
        assert!(s.live(Kind::Spotify, 1000. + MINUTES_5 - 1.) && !s.live(Kind::Spotify, 1000. + MINUTES_5));
    }
    #[test]
    fn keeps_the_song_through_a_short_gap() {
        let mut s = Sources::default();
        s.set(t(true), None, true, 0.);
        s.set(None, None, true, 1000.);
        s.set(None, None, true, 3000.);
        assert!(s.spotify.is_some());
        s.set(None, None, true, 4000.);
        assert!(s.spotify.is_none() && s.message(Kind::Spotify, 0.)["state"] == "stopped");
        s.set(None, None, false, 4000.);
        assert_eq!(s.message(Kind::Spotify, 0.)["state"], "missing");
    }
    #[test]
    fn position_moves_only_while_playing() {
        assert_eq!(t(true).unwrap().position(1200.), 300.);
        assert_eq!(t(true).unwrap().position(9999.), 1000.);
        assert_eq!(t(false).unwrap().position(1200.), 100.);
    }
}
