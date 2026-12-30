//! Which lyrics belong to the song on screen: what to ask lrclib.net, and which answer to trust. A port of ../../Lyrics.swift; change both together.
use regex::Regex;
use serde_json::Value;
use std::{collections::HashSet, sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

/// The time in ms, and the text.
pub type Lines = Vec<(i64, String)>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub seconds: i64,
    pub video: bool, // from an app other than Spotify, where the title may be a video title
}
macro_rules! re {
    ($p:expr) => {{
        static R: LazyLock<Regex> = LazyLock::new(|| Regex::new($p).unwrap());
        &*R
    }};
}

// MARK: What to ask

/// The addresses to try, one after the other, until one has the song.
pub fn requests(s: &Song) -> Vec<String> {
    if s.title.is_empty() || !(30..=3600).contains(&s.seconds) { return vec![] }
    let url = |path: &str, q: &[(&str, &str)]| {
        let q: Vec<String> = q.iter().filter(|x| !x.1.is_empty()).map(|(k, v)| format!("{k}={}", encode(v))).collect();
        format!("https://lrclib.net/api/{path}?{}", q.join("&"))
    };
    let album = || {
        let guest = guests(&s.title).into_iter().next().unwrap_or_default();
        (!s.album.is_empty()).then(|| url("search", &[("q", trim(&format!("{} {guest}", s.album)))]))
    };
    if !s.video {
        let short = plain(&s.title);
        let mut l = vec![
            url("get", &[("track_name", &s.title), ("artist_name", &s.artist), ("album_name", &s.album), ("duration", &s.seconds.to_string())]),
            url("search", &[("track_name", &short), ("artist_name", first_artist(&s.artist))]),
            url("search", &[("track_name", &short)]),
        ];
        l.extend(album());
        return l;
    }
    // Titles of ordinary videos are not sent: only those that look like a song.
    let Some((artist, title)) = names(s) else { return vec![] };
    let mut l = vec![url("search", &[("track_name", &title), ("artist_name", &artist)]), url("search", &[("q", &format!("{artist} {title}"))])];
    l.extend(album());
    l
}
fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
/// The artist and the song in a video title, or None if it doesn't look like a song.
fn names(s: &Song) -> Option<(String, String)> {
    if !(60..=900).contains(&s.seconds) { return None }
    let channel = re!(r"(?i)\s*-\s*Topic$|\s*VEVO$").replace_all(&s.artist, "").into_owned();
    // YouTube Music and music players give an album. Artist channels made by YouTube end in "- Topic".
    if !s.album.is_empty() || s.artist.ends_with("- Topic") {
        return (!channel.is_empty()).then(|| (first_artist(&channel).into(), plain(&s.title)));
    }
    let marked = re!(r"(?i)\b(m/?v|music video|official (audio|video)|lyrics?|visuali[sz]er)\b|뮤직비디오|뮤비|가사").is_match(&s.title);
    if !marked && channel == s.artist { return None }
    let t = re!(r"\s*[(\[【（][^)\]】）]*[)\]】）]").replace_all(&s.title, "").replace('–', "-");
    let t = re!(r"(?i)\b(official\s+)?(m/?v|music video|audio|video|lyrics?( video)?|visuali[sz]er)\b|뮤직비디오|뮤비|가사").replace_all(&t, "").into_owned();
    let t = trim(&t);
    let parts: Vec<&str> = t.split(" - ").map(trim).filter(|p| !p.is_empty()).collect();
    if parts.len() >= 2 { return Some((first_artist(parts[0]).into(), plain(parts[1]))) }
    (!t.is_empty() && !channel.is_empty()).then(|| (channel, plain(t)))
}
fn trim(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || "-–—|_'\"‘’“”".contains(c))
}
/// The title without additions such as (feat. …), [MV] or - Remastered 2011.
fn plain(s: &str) -> String {
    let mut t = s.replace(['–', '—'], "-");
    for r in [re!(r"\s*[(\[【（][^)\]】）]*[)\]】）]"), re!(r"(?i)\s+-\s+[^-]*\b(remaster(ed)?|version|edit|mix|live|mono|stereo|from)\b.*$"), re!(r"(?i)\s+(feat|ft)\.?\s.*$")] {
        t = r.replace_all(&t, "").into_owned();
    }
    let t = re!(r"\s+").replace_all(&t, " ").into_owned();
    if trim(&t).is_empty() { s.into() } else { trim(&t).into() }
}
fn first_artist(s: &str) -> &str {
    trim(s.split([',', '&', ';', '(']).next().unwrap_or(s))
}
/// The names after "feat." in a title.
fn guests(title: &str) -> Vec<String> {
    let Some(m) = re!(r"(?i)\b(?:feat|ft)\b\.?\s*([^)\]]+)").captures(title) else { return vec![] };
    m[1].replace(" of ", ",").split([',', '&']).map(trim).filter(|g| !g.is_empty()).map(Into::into).collect()
}

// MARK: What came back

/// Letters and digits only, without case, accents and full-width forms.
fn key(s: &str) -> String {
    s.nfkd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).nfc().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}
fn latin(s: &str) -> bool {
    s.chars().all(|c| (c as u32) < 0x250)
}
fn text<'a>(r: &'a Value, k: &str) -> &'a str {
    r[k].as_str().unwrap_or("")
}
fn alike(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && (a.contains(b) || b.contains(a))
}
/// The best record that is surely this song. The length must match, or the lines would come at the wrong time.
pub fn pick(data: &[u8], s: &Song) -> Option<Lines> {
    let j: Value = serde_json::from_slice(data).ok()?;
    let exact = j.is_object();
    let all = match j { Value::Array(l) => l, o => vec![o] };
    let (artist, title) = if s.video { names(s)? } else { (first_artist(&s.artist).into(), plain(&s.title)) };
    let (title, artist) = (key(&title), key(&artist));
    let mut best: Option<(f64, Lines)> = None;
    for r in &all {
        let (Some(t), Some(sec)) = (r["syncedLyrics"].as_str(), r["duration"].as_f64()) else { continue };
        let (off, who) = ((sec - s.seconds as f64).abs(), key(text(r, "artistName")));
        if !exact {
            if title.is_empty() || key(&plain(text(r, "trackName"))) != title { continue }
            // The same artist may be written in Korean here and in English there. Then the length has to match closely.
            if !alike(&who, &artist) && !(latin(&who) != latin(&artist) && off <= 1.) { continue }
        }
        if off > 3. || best.as_ref().is_some_and(|b| off >= b.0) { continue }
        let l = parse(t);
        if l.len() > 1 { best = Some((off, l)) }
    }
    best.map(|b| b.1).or_else(|| if exact { None } else { translated(&all, s, &title, &artist) })
}
/// The same song under a title in another language: same album and length. Refused when another song on the album could be meant.
fn translated(all: &[Value], s: &Song, title: &str, artist: &str) -> Option<Lines> {
    let album = key(&s.album);
    let with: Vec<String> = guests(&s.title).iter().map(|g| key(g)).filter(|g| !g.is_empty()).collect();
    if album.is_empty() || title.is_empty() { return None }
    let (mut names, mut best): (HashSet<String>, Option<(f64, Lines)>) = Default::default();
    for r in all {
        let (full, by) = (text(r, "trackName"), text(r, "artistName"));
        let (name, who) = (key(&plain(full)), key(by));
        let Some(sec) = r["duration"].as_f64().filter(|_| key(text(r, "albumName")) == album && name != title && !name.is_empty()) else { continue };
        let off = (sec - s.seconds as f64).abs();
        if off > 1. || who.is_empty() || artist.is_empty() || !(alike(&who, artist) || latin(&who) != latin(artist)) { continue }
        let both = key(&format!("{full}{by}"));
        if !with.is_empty() && !with.iter().any(|g| both.contains(g)) { continue } // other guests: another song
        // A different title in the same script is another song of the same length.
        if latin(&name) == latin(title) { return None }
        names.insert(name);
        if best.as_ref().is_none_or(|b| off < b.0) {
            let l = parse(text(r, "syncedLyrics"));
            if l.len() > 1 { best = Some((off, l)) }
        }
    }
    best.filter(|_| names.len() == 1).map(|b| b.1)
}
/// LRC text: [mm:ss.xx] before each line, sometimes several, and sometimes an [offset:ms] tag.
fn parse(text: &str) -> Lines {
    let (mut out, mut offset) = (Lines::new(), 0);
    for raw in text.lines().take(2000) {
        if let Some(m) = re!(r"(?i)^\s*\[offset:\s*([+-]?[0-9]{1,6})\s*\]").captures(raw) {
            offset = m[1].parse().unwrap_or(0);
            continue;
        }
        let (mut rest, mut times) = (raw, vec![]);
        while let Some(m) = re!(r"^\s*\[([0-9]{1,3}):([0-9]{1,2})(?:[.:]([0-9]{1,3}))?\]").captures(rest) {
            let n = |s: &str| s.parse::<i64>().unwrap_or(0);
            times.push((n(&m[1]) * 60 + n(&m[2])) * 1000 + m.get(3).map_or(0, |f| n(&format!("{:0<3}", f.as_str()))));
            rest = &rest[m[0].len()..];
        }
        let line: String = re!(r"<[0-9]+:[0-9]+(\.[0-9]+)?>").replace_all(rest, "").trim().chars().take(200).collect();
        out.extend(times.into_iter().map(|t| (t, line.clone())));
    }
    // A positive offset means the lines come earlier.
    out.iter_mut().for_each(|l| l.0 = (l.0 - offset).max(0));
    out.sort_by_key(|l| l.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const LRC: &str = "[00:01.00]one\n[00:02.50]two";
    fn song(title: &str, artist: &str, album: &str, seconds: i64, video: bool) -> Song {
        Song { title: title.into(), artist: artist.into(), album: album.into(), seconds, video }
    }
    fn rec(title: &str, artist: &str, album: &str, sec: f64) -> Value {
        json!({"trackName": title, "artistName": artist, "albumName": album, "duration": sec, "syncedLyrics": LRC})
    }
    fn found(s: &Song, r: Value) -> bool {
        pick(r.to_string().as_bytes(), s).is_some()
    }
    #[test]
    fn asks_for_the_song_and_keeps_ordinary_videos_private() {
        let r = requests(&song("Q&A + B (feat. X)", "A, B", "", 200, false));
        assert_eq!(r[0], "https://lrclib.net/api/get?track_name=Q%26A%20%2B%20B%20%28feat.%20X%29&artist_name=A%2C%20B&duration=200");
        assert_eq!(r[1], "https://lrclib.net/api/search?track_name=Q%26A%20%2B%20B&artist_name=A");
        assert_eq!(r.len(), 3);
        assert_eq!(requests(&song("BAAAM (feat. Muzie of UV)", "Dynamic Duo", "LUCKYNUMBERS", 232, false))[3], "https://lrclib.net/api/search?q=LUCKYNUMBERS%20Muzie");
        for s in [song("My holiday in Busan", "Someone", "", 300, true), song("Interview - part 1", "News", "", 300, true), song("A - B MV", "Label", "", 3000, true), song("x", "y", "", 10, false)] {
            assert!(requests(&s).is_empty(), "{s:?}");
        }
    }
    #[test]
    fn reads_the_artist_and_title_from_a_video() {
        let n = |t: &str, a: &str, al: &str| names(&song(t, a, al, 200, true));
        let is = |a: &str, t: &str| Some((a.to_string(), t.to_string()));
        assert_eq!(n("[MV] 아이유(IU) - 밤편지 (Through the Night)", "1theK", ""), is("아이유", "밤편지"));
        assert_eq!(n("Adele - Hello (Official Music Video)", "AdeleVEVO", ""), is("Adele", "Hello"));
        assert_eq!(n("Hello", "Adele - Topic", ""), is("Adele", "Hello"));
        assert_eq!(n("Hello - Remastered 2011", "Adele, B", "25"), is("Adele", "Hello"));
        assert_eq!(n("Hello official video", "AdeleVEVO", ""), is("Adele", "Hello"));
    }
    #[test]
    fn trusts_only_the_same_song() {
        let s = song("Beyoncé Song - Live", "Ａdele", "", 200, false);
        assert!(found(&s, json!([rec("beyonce song", "ADELE", "", 202.4)])));
        assert!(!found(&s, json!([rec("Beyonce Song", "Adele", "", 204.)])));
        assert!(!found(&s, json!([rec("Another", "Adele", "", 200.)])));
        assert!(!found(&s, json!([rec("Beyonce Song", "Someone", "", 200.)])));
        assert!(found(&s, json!([rec("Beyonce Song", "아델", "", 200.6)])));
        assert!(!found(&s, json!([rec("Beyonce Song", "아델", "", 202.)])));
        assert!(found(&s, rec("any", "any", "", 200.)));
        assert!(!found(&s, json!({"message": "not found"})) && pick(b"<html>", &s).is_none());
    }
    #[test]
    fn finds_a_translated_title_only_when_it_is_clear() {
        let s = song("BAAAM (feat. Muzie of UV)", "다이나믹 듀오", "LUCKYNUMBERS", 232, false);
        let hit = || rec("뱀 (feat. Muzie)", "Dynamic Duo", "Luckynumbers", 232.);
        assert!(found(&s, json!([hit()])));
        assert!(!found(&s, json!([hit(), rec("날개 (feat. Muzie)", "Dynamic Duo", "Luckynumbers", 231.5)])));
        assert!(!found(&s, json!([hit(), rec("Airplane (feat. Muzie)", "Dynamic Duo", "Luckynumbers", 232.)])));
        assert!(!found(&s, json!([rec("뱀 (feat. 다른 사람)", "Dynamic Duo", "Luckynumbers", 232.)])));
        assert!(!found(&s, json!([rec("뱀 (feat. Muzie)", "Dynamic Duo", "Other", 232.)])));
        assert!(!found(&s, json!([rec("뱀 (feat. Muzie)", "Dynamic Duo", "Luckynumbers", 234.)])));
    }
    #[test]
    fn reads_timed_lines() {
        let l = parse("[ar:x]\r\n[offset:+500]\r\n[00:10.5][01:00.25] <00:10.50>again \r\n[00:05]first\r\nno time\r\n[00:00.1]");
        let want: Lines = vec![(0, "".into()), (4500, "first".into()), (10000, "again".into()), (59750, "again".into())];
        assert_eq!(l, want);
    }
}
