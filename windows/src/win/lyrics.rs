//! Asks lrclib.net for the lyrics of the song on screen. Nothing is sent while lyrics are turned off.
use super::{calendar::agent, post, Event};
use crate::lyrics::{pick, requests, Lines, Song};
use std::{sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender}, time::{Duration, Instant, SystemTime}};

pub fn start() -> Sender<Option<Song>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || Worker { found: vec![], held: Instant::now() }.run(rx));
    tx
}
struct Worker {
    found: Vec<(Song, Lines)>,
    /// The server asked not to be called before this time.
    held: Instant,
}
impl Worker {
    fn run(&mut self, rx: Receiver<Option<Song>>) {
        let mut next = rx.recv().ok();
        while let Some(s) = next {
            next = s.and_then(|s| self.song(s, &rx)).or_else(|| rx.recv().ok());
        }
    }
    /// Asks one question at a time, and the next only if the one before found nothing. Returns early if another song comes.
    fn song(&mut self, s: Song, rx: &Receiver<Option<Song>>) -> Option<Option<Song>> {
        if let Some((_, l)) = self.found.iter().find(|f| f.0 == s) {
            post(Event::Lyrics(s.clone(), l.clone()));
            return None;
        }
        let mut wait = Duration::from_millis(800); // songs skipped quickly are never looked up
        for url in requests(&s) {
            let mut tries = 0;
            loop {
                match rx.recv_timeout(wait.max(self.held.saturating_duration_since(Instant::now()))) {
                    Ok(n) => return Some(n),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return None,
                }
                let (status, body, retry) = download(&url).unwrap_or_default();
                if status == 429 || status == 503 { // the server says how long to wait
                    let some = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.subsec_millis()) as f64 / 1000.;
                    self.held = Instant::now() + Duration::from_secs_f64(retry.unwrap_or(30.).clamp(1., 3600.) * (1. + 0.3 * some));
                }
                if status == 200 {
                    if let Some(l) = pick(&body, &s) {
                        self.keep(s, l);
                        return None;
                    }
                }
                if [200, 400, 404].contains(&status) { break }
                if tries == 3 { return None } // no network, for example
                tries += 1;
                wait = Duration::from_secs(20 * tries);
            }
            wait = Duration::from_millis(400);
        }
        self.keep(s, vec![]);
        None
    }
    fn keep(&mut self, s: Song, l: Lines) {
        if self.found.len() == 40 { self.found.remove(0); }
        self.found.push((s.clone(), l.clone()));
        if !l.is_empty() { post(Event::Lyrics(s, l)) }
    }
}
fn download(url: &str) -> Option<(u16, Vec<u8>, Option<f64>)> {
    let mut r = agent(Duration::from_secs(20)).get(url).header("User-Agent", concat!("Tunepaper v", env!("CARGO_PKG_VERSION"))).config().http_status_as_error(false).build().call().ok()?;
    let retry = r.headers().get("Retry-After").and_then(|v| v.to_str().ok()?.parse::<f64>().ok()).filter(|v| v.is_finite());
    let status = r.status().as_u16();
    Some((status, r.body_mut().with_config().limit(8_000_000).read_to_vec().unwrap_or_default(), retry))
}
