//! Downloads calendar addresses and works out which events to show, away from the window thread.
use super::{post, store::Feed, Event};
use crate::ics::Calendar;
use chrono::{Days, Local, NaiveTime, TimeZone};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender}, time::{Duration, Instant}};

pub enum Cmd {
    Feeds(Vec<Feed>),
    Range(i64, i64),
    Add(String),
    Refresh,
    /// Send everything again, such as after midnight.
    Show,
}
const EVERY: Duration = Duration::from_secs(600);
const RETRY: Duration = Duration::from_secs(60);
const COLORS: [&str; 6] = ["#5b9bf0", "#4fc08d", "#f0a04b", "#c98bdb", "#ef7d7d", "#4dbcc9"];

pub fn color(n: usize) -> &'static str {
    COLORS[n % COLORS.len()]
}
/// The https form of an address, or None if it is not a web address.
pub fn address(s: &str) -> Option<String> {
    let s = s.trim();
    let rest = s.split_once("://").filter(|(k, _)| k.eq_ignore_ascii_case("https") || k.eq_ignore_ascii_case("webcal") || k.eq_ignore_ascii_case("webcals"))?.1;
    (!host(rest).is_empty() && s.bytes().all(|b| b.is_ascii_graphic())).then(|| format!("https://{rest}"))
}
pub fn host(url: &str) -> &str {
    let r = url.split_once("://").map_or(url, |x| x.1);
    let h = r.split(['/', '?', '#']).next().unwrap_or("");
    h.rsplit('@').next().unwrap_or("")
}

pub fn start() -> Sender<Cmd> {
    let (tx, rx) = channel();
    std::thread::spawn(move || Worker::default().run(rx));
    tx
}
#[derive(Default)]
struct Worker {
    feeds: Vec<Feed>,
    files: HashMap<String, Calendar>, // by address
    stale: Vec<String>,
    range: Option<(i64, i64)>,
    due: Option<Instant>,
}
impl Worker {
    fn run(&mut self, rx: Receiver<Cmd>) {
        loop {
            let wait = self.due.map_or(EVERY, |d| d.saturating_duration_since(Instant::now()));
            match rx.recv_timeout(wait) {
                Ok(Cmd::Feeds(f)) => {
                    let new = f.iter().any(|x| !self.files.contains_key(&x.url));
                    self.files.retain(|u, _| f.iter().any(|x| x.url == *u));
                    self.feeds = f;
                    self.show();
                    if new { self.refresh() }
                }
                Ok(Cmd::Range(a, b)) => {
                    self.range = Some((a, b));
                    self.show_range();
                }
                Ok(Cmd::Add(url)) => self.add(url),
                Ok(Cmd::Show) => self.show(),
                Ok(Cmd::Refresh) | Err(RecvTimeoutError::Timeout) => self.refresh(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
    fn add(&mut self, text: String) {
        let Some(url) = address(&text) else { return post(Event::FeedChecked(Err("feedsBad"))) };
        if self.feeds.iter().any(|f| f.url == url) {
            return post(Event::FeedChecked(Err("feedsDup")));
        }
        let Some(c) = download(&url) else { return post(Event::FeedChecked(Err("feedsFail"))) };
        let (name, color) = (c.name.clone(), c.color.clone());
        self.files.insert(url.clone(), c);
        post(Event::FeedChecked(Ok((url, name, color))));
    }
    fn refresh(&mut self) {
        self.stale.clear();
        for f in &self.feeds {
            match download(&f.url) {
                Some(c) => { self.files.insert(f.url.clone(), c); }
                None => self.stale.push(f.id.clone()),
            }
        }
        self.due = Some(Instant::now() + if self.stale.is_empty() { EVERY } else { RETRY });
        post(Event::Stale(self.stale.clone()));
        self.show();
    }
    fn show(&self) {
        let today = Local::now().date_naive();
        let at = |n| (today + Days::new(n)).and_time(NaiveTime::MIN);
        let ms = |t| Local.from_local_datetime(&t).earliest().map_or(0, |d| d.timestamp_millis());
        post(Event::Calendar(self.message("calendar", ms(at(0)), ms(at(7)))));
        self.show_range();
    }
    fn show_range(&self) {
        if let Some((a, b)) = self.range {
            let mut m = self.message("range", a, b);
            m["start"] = a.into();
            m["end"] = b.into();
            post(Event::Calendar(m));
        }
    }
    fn message(&self, kind: &str, from: i64, to: i64) -> Value {
        let on: Vec<_> = self.feeds.iter().filter(|f| !f.hidden).collect();
        let state = if self.feeds.is_empty() { "denied" } else if !on.is_empty() && !on.iter().any(|f| self.files.contains_key(&f.url)) { "loading" } else { "ok" };
        let events: Vec<Value> = on.iter().filter_map(|f| Some((f, self.files.get(&f.url)?))).flat_map(|(f, c)| {
            c.events(from, to).into_iter().map(|e| json!({"title": e.title, "start": e.start, "end": e.end, "allDay": e.all_day, "location": e.location, "color": f.color}))
        }).collect();
        json!({"type": kind, "state": state, "events": events})
    }
}
/// Https only, checked against the certificates that Windows trusts.
pub fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().https_only(true).timeout_global(Some(timeout))
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build()).build().into()
}
/// The address is a secret, so errors are never logged with it.
fn download(url: &str) -> Option<Calendar> {
    let mut r = agent(Duration::from_secs(30)).get(url).header("User-Agent", "Tunepaper").call().ok()?;
    let b = r.body_mut().with_config().limit(20_000_000).read_to_vec().ok()?;
    Calendar::parse(&String::from_utf8_lossy(&b))
}
